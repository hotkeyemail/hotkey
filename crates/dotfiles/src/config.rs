//! One user-editable TOML file with a schema, kept in memory and in step with the disk.
//!
//! The file belongs to the person. [`ConfigFile`] never overwrites one it cannot read:
//! a file that is not valid runs on the defaults, refuses saves and says what is wrong
//! until it is fixed or reset. A save changes only the keys that changed, so comments,
//! spacing and keys the schema does not name survive. An outside edit is picked up by
//! [`ConfigFile::reload`].
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, PoisonError},
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{
    document::{self, Entry},
    file::{self, FileError, FileStamp},
};

/// The most ignored keys a [`ConfigStatus`] lists; a file of unknown keys is still
/// bounded.
pub const MAX_IGNORED_KEYS: usize = 8;

/// A value the schema refuses, with the key it was found under.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidValue {
    pub key: String,
}

/// What a configuration file holds and accepts.
pub trait ConfigSchema: Serialize + DeserializeOwned + Clone + Default + PartialEq {
    /// The keys the schema names. Keys of the file outside it are reported as ignored
    /// and left alone when the file is saved.
    const KEYS: &'static [Entry];

    /// The commented default file: written on first launch and when the file is reset.
    const TEMPLATE: &'static str;

    /// Checks the value against its limits.
    ///
    /// # Errors
    ///
    /// The key of the first value outside its limits.
    fn validate(&self) -> Result<(), InvalidValue>;

    /// Puts a hand-edited value in canonical form, such as sorting a list.
    fn normalize(&mut self) {}
}

/// Why a file is not in use.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ConfigProblem {
    /// The path is not a readable regular file.
    Unreadable,
    TooLarge,
    NotUtf8,
    /// The text is not TOML. The line is where the parser stopped, when it says.
    Syntax {
        line: Option<u32>,
    },
    /// A value is the wrong kind or outside its limits. The key and line are given when
    /// they are known.
    InvalidValue {
        key: Option<String>,
        line: Option<u32>,
    },
    /// The default file could not be written, so the app runs on the defaults.
    NotCreated,
}

impl ConfigProblem {
    /// Whether saving would overwrite a file the person should look at first.
    fn blocks_saves(&self) -> bool {
        !matches!(self, Self::NotCreated)
    }
}

/// The health of a file: what, if anything, keeps it from being used, and the keys it
/// has that the app does not know.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConfigStatus {
    pub problem: Option<ConfigProblem>,
    pub ignored_keys: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    /// The value is outside the schema's limits.
    Invalid,
    /// The file on disk is not valid, so nothing was written. See [`ConfigFile::status`].
    FileInvalid,
    Unavailable,
    /// The file would be larger than the allowed size.
    TooLarge,
    WriteFailed,
    /// The file was replaced but the directory could not be synchronized: the next
    /// [`ConfigFile::reload`] shows what is on disk.
    CommitUncertain,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Invalid => "the settings are not valid",
            Self::FileInvalid => "the file is not valid, so it was left as it is",
            Self::Unavailable => "the file is not available",
            Self::TooLarge => "the file would be too large",
            Self::WriteFailed => "the file could not be written",
            Self::CommitUncertain => "the file was written but could not be synchronized",
        })
    }
}

impl std::error::Error for ConfigError {}

impl From<FileError> for ConfigError {
    fn from(error: FileError) -> Self {
        match error {
            FileError::Unavailable | FileError::InvalidEncoding => Self::Unavailable,
            FileError::TooLarge => Self::TooLarge,
            FileError::WriteFailed => Self::WriteFailed,
            FileError::CommitUncertain => Self::CommitUncertain,
        }
    }
}

/// What the file held when it was last looked at.
struct Evaluation<T> {
    /// The value in use: the file's, or the defaults while the file is missing or invalid.
    value: T,
    status: ConfigStatus,
    stamp: Option<FileStamp>,
    /// The file's text, when it was read.
    text: Option<String>,
}

impl<T: ConfigSchema> Evaluation<T> {
    fn defaults(status: ConfigStatus, stamp: Option<FileStamp>, text: Option<String>) -> Self {
        Self {
            value: T::default(),
            status,
            stamp,
            text,
        }
    }

    fn broken(problem: ConfigProblem, stamp: Option<FileStamp>, text: Option<String>) -> Self {
        Self::defaults(
            ConfigStatus {
                problem: Some(problem),
                ignored_keys: Vec::new(),
            },
            stamp,
            text,
        )
    }
}

fn line_number(line: Option<usize>) -> Option<u32> {
    line.and_then(|line| u32::try_from(line).ok())
}

/// Resolves the complete path in the spanned document, including table and dotted keys.
fn line_of_key(text: &str, key: &str) -> Option<u32> {
    let document = toml_edit::Document::parse(text).ok()?;
    let mut item = document.as_item();
    for segment in key.split('.') {
        item = item.as_table_like()?.get(segment)?;
    }
    let offset = item.span()?.start;
    u32::try_from(
        text.as_bytes()[..offset]
            .iter()
            .filter(|byte| **byte == b'\n')
            .count()
            + 1,
    )
    .ok()
}

fn problem_of(error: FileError) -> ConfigProblem {
    match error {
        FileError::TooLarge => ConfigProblem::TooLarge,
        FileError::InvalidEncoding => ConfigProblem::NotUtf8,
        FileError::Unavailable | FileError::WriteFailed | FileError::CommitUncertain => {
            ConfigProblem::Unreadable
        }
    }
}

fn evaluate<T: ConfigSchema>(path: &Path) -> Evaluation<T> {
    evaluate_read(file::read(path))
}

fn evaluate_read<T: ConfigSchema>(
    read: Result<Option<file::Contents>, FileError>,
) -> Evaluation<T> {
    let contents = match read {
        Ok(Some(contents)) => contents,
        Ok(None) => return Evaluation::defaults(ConfigStatus::default(), None, None),
        Err(error) => {
            return Evaluation::broken(problem_of(error), None, None);
        }
    };
    let stamp = Some(contents.stamp);
    let text = contents.text;
    let document = match document::parse(&text) {
        Ok(document) => document,
        Err(error) => {
            let problem = ConfigProblem::Syntax {
                line: line_number(error.line),
            };
            return Evaluation::broken(problem, stamp, Some(text));
        }
    };
    let mut value: T = match document::deserialize(&text) {
        Ok(value) => value,
        Err(error) => {
            let problem = ConfigProblem::InvalidValue {
                key: None,
                line: line_number(error.line),
            };
            return Evaluation::broken(problem, stamp, Some(text));
        }
    };
    value.normalize();
    if let Err(invalid) = value.validate() {
        let problem = ConfigProblem::InvalidValue {
            line: line_of_key(&text, &invalid.key),
            key: Some(invalid.key),
        };
        return Evaluation::broken(problem, stamp, Some(text));
    }
    let mut ignored_keys = document::unknown_keys(&document, T::KEYS);
    ignored_keys.truncate(MAX_IGNORED_KEYS);
    Evaluation {
        value,
        status: ConfigStatus {
            problem: None,
            ignored_keys,
        },
        stamp,
        text: Some(text),
    }
}

struct Snapshot<T> {
    pending_reload: bool,
    text: Option<String>,
    value: T,
    status: ConfigStatus,
    stamp: Option<FileStamp>,
}

pub struct ConfigFile<T> {
    path: PathBuf,
    snapshot: Mutex<Snapshot<T>>,
    /// Serializes everything that touches the file, so the file and the snapshot cannot
    /// diverge. Never held while the snapshot is read by another thread.
    writing: Mutex<()>,
}

fn locked<V>(mutex: &Mutex<V>) -> MutexGuard<'_, V> {
    // A poisoned lock still holds a whole value: every update replaces it in one step.
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T: ConfigSchema> ConfigFile<T> {
    /// Reads the file. A missing file starts from the defaults and an invalid one runs
    /// on them without being touched; neither keeps the application from opening.
    pub fn open(path: PathBuf) -> Self {
        let evaluation = evaluate::<T>(&path);
        Self {
            path,
            snapshot: Mutex::new(Snapshot {
                pending_reload: false,
                value: evaluation.value,
                status: evaluation.status,
                stamp: evaluation.stamp,
                text: evaluation.text,
            }),
            writing: Mutex::new(()),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The value in use.
    pub fn current(&self) -> T {
        locked(&self.snapshot).value.clone()
    }

    pub fn status(&self) -> ConfigStatus {
        locked(&self.snapshot).status.clone()
    }

    /// The value in use and its status from one look, so a reload finishing in between
    /// cannot pair one file's value with the other's status.
    pub fn snapshot(&self) -> (T, ConfigStatus) {
        let snapshot = locked(&self.snapshot);
        (snapshot.value.clone(), snapshot.status.clone())
    }

    fn store(&self, evaluation: Evaluation<T>) {
        *locked(&self.snapshot) = Snapshot {
            pending_reload: false,
            value: evaluation.value,
            status: evaluation.status,
            stamp: evaluation.stamp,
            text: evaluation.text,
        };
    }

    /// Writes the commented default file when there is none, so a person can open it and
    /// see every setting. When it cannot be written the app still runs on the defaults,
    /// and [`ConfigProblem::NotCreated`] says so.
    pub fn create_missing(&self) {
        let _writing = locked(&self.writing);
        if !matches!(file::stamp(&self.path), Ok(None)) {
            return;
        }
        match file::write(&self.path, T::TEMPLATE) {
            Ok(_) => self.store(evaluate::<T>(&self.path)),
            Err(_) => {
                let mut snapshot = locked(&self.snapshot);
                snapshot.status.problem = Some(ConfigProblem::NotCreated);
            }
        }
    }

    /// Stores what `change` makes of the value in use, editing only the keys that
    /// changed. The file is read again first, so an edit made since the last look is
    /// kept; an invalid file is refused and left as it is.
    ///
    /// # Errors
    ///
    /// [`ConfigError::FileInvalid`] when the file on disk cannot be used,
    /// [`ConfigError::Invalid`] for a value outside the schema's limits, and the file's
    /// own failures.
    pub fn update(&self, change: impl FnOnce(&T) -> T) -> Result<(), ConfigError> {
        self.update_with_previous(|fresh, _previous| change(fresh))
    }

    /// Applies a submitted change against fresh disk state using the pre-save snapshot.
    /// Both values are sampled under the write lock, so concurrent saves are serialized.
    pub(crate) fn update_with_previous(
        &self,
        change: impl FnOnce(&T, &T) -> T,
    ) -> Result<(), ConfigError> {
        let _writing = locked(&self.writing);
        let fresh = evaluate::<T>(&self.path);
        if fresh
            .status
            .problem
            .as_ref()
            .is_some_and(ConfigProblem::blocks_saves)
        {
            let mut snapshot = locked(&self.snapshot);
            let pending_reload = snapshot.pending_reload
                || snapshot.value != fresh.value
                || snapshot.status != fresh.status;
            *snapshot = Snapshot {
                value: fresh.value,
                status: fresh.status,
                stamp: fresh.stamp,
                text: fresh.text,
                pending_reload,
            };
            return Err(ConfigError::FileInvalid);
        }
        let mut value = change(&fresh.value, &self.current());
        value.normalize();
        value.validate().map_err(|_| ConfigError::Invalid)?;
        let base = fresh.text.as_deref().unwrap_or(T::TEMPLATE);
        let mut document = document::parse(base).map_err(|_| ConfigError::FileInvalid)?;
        let updated = document::to_document(&value).map_err(|_| ConfigError::Invalid)?;
        let defaults = document::to_document(&T::default()).map_err(|_| ConfigError::Invalid)?;
        document::merge(&mut document, &updated, &defaults, T::KEYS);
        let text = document.to_string();
        let stamp = file::write(&self.path, &text)?;
        let mut ignored_keys = document::unknown_keys(&document, T::KEYS);
        ignored_keys.truncate(MAX_IGNORED_KEYS);
        self.store(Evaluation {
            value,
            status: ConfigStatus {
                problem: None,
                ignored_keys,
            },
            stamp: Some(stamp),
            text: Some(text),
        });
        Ok(())
    }

    /// Looks at the file again and, when it changed since the last look, takes it in.
    /// Says whether the value or the status in use changed, so a front end can tell the
    /// person. A save made through this file does not count as a change.
    pub fn reload(&self) -> bool {
        let _writing = locked(&self.writing);
        let observed = file::read(&self.path);
        {
            let snapshot = locked(&self.snapshot);
            // Dotfiles tools can preserve timestamps and size. Only matching bounded
            // contents prove a successful read unchanged; read errors are retried.
            let unchanged = match &observed {
                Ok(Some(contents)) => {
                    snapshot.stamp == Some(contents.stamp)
                        && snapshot.text.as_ref() == Some(&contents.text)
                }
                Ok(None) => snapshot.stamp.is_none() && snapshot.status.problem.is_none(),
                Err(_) => false,
            };
            if !snapshot.pending_reload && unchanged {
                return false;
            }
        }
        let fresh = evaluate_read::<T>(observed);
        let mut snapshot = locked(&self.snapshot);
        let changed = snapshot.pending_reload
            || snapshot.value != fresh.value
            || snapshot.status != fresh.status;
        *snapshot = Snapshot {
            pending_reload: false,
            value: fresh.value,
            status: fresh.status,
            stamp: fresh.stamp,
            text: fresh.text,
        };
        changed
    }

    /// Replaces the file with the commented default one, after copying what was there to
    /// `<file>.bak`. This is how a person gets out of an invalid file without editing it.
    ///
    /// # Errors
    ///
    /// The failures of the copy or of the write; the file is untouched if the copy fails.
    pub fn reset(&self) -> Result<(), ConfigError> {
        let _writing = locked(&self.writing);
        // A retry after an uncertain commit finds the default file already in place.
        // Copying it then would replace the copy of the person's file with the default.
        let already_default = matches!(
            file::read(&self.path),
            Ok(Some(contents)) if contents.text == T::TEMPLATE
        );
        if !already_default {
            file::backup(&self.path)?;
        }
        file::write(&self.path, T::TEMPLATE)?;
        self.store(evaluate::<T>(&self.path));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use serde::Deserialize;

    use super::*;
    use crate::{document::Kind, test_support::TestDirectory};

    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    #[serde(default, rename_all = "camelCase")]
    struct Sample {
        theme: String,
        undo_seconds: u32,
        folded: Vec<u32>,
        account: Option<u32>,
    }

    impl Default for Sample {
        fn default() -> Self {
            Self {
                theme: "system".into(),
                undo_seconds: 10,
                folded: Vec::new(),
                account: None,
            }
        }
    }

    impl ConfigSchema for Sample {
        const KEYS: &'static [Entry] = &[
            Entry {
                key: "theme",
                kind: Kind::Value,
            },
            Entry {
                key: "undoSeconds",
                kind: Kind::Value,
            },
        ];
        const TEMPLATE: &'static str = "# Sample settings.\ntheme = \"system\" # system, light or dark\nundoSeconds = 10 # 0 to 60\n";

        fn validate(&self) -> Result<(), InvalidValue> {
            if self.undo_seconds > 60 {
                return Err(InvalidValue {
                    key: "undoSeconds".into(),
                });
            }
            Ok(())
        }

        fn normalize(&mut self) {
            self.folded.sort_unstable();
        }
    }

    fn setup(text: Option<&str>) -> (TestDirectory, PathBuf) {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        if let Some(text) = text {
            fs::write(&path, text).expect("fixture");
        }
        (dir, path)
    }

    fn on_disk(path: &Path) -> String {
        fs::read_to_string(path).expect("file")
    }

    #[test]
    fn reload_detects_same_length_edits_with_preserved_modification_times() {
        let (_dir, path) = setup(Some("undoSeconds = 20\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        let modified = fs::metadata(&path)
            .expect("metadata")
            .modified()
            .expect("mtime");
        fs::write(&path, "undoSeconds = 30\n").expect("edit");
        fs::File::options()
            .write(true)
            .open(&path)
            .expect("open")
            .set_modified(modified)
            .expect("restore mtime");
        assert_eq!(
            file::stamp(&path).expect("stamp"),
            locked(&file.snapshot).stamp
        );
        assert!(file.reload());
        assert_eq!(file.current().undo_seconds, 30);
        assert!(!file.reload());
        fs::write(&path, "# note\nundoSeconds = 30\n").expect("comment-only edit");
        assert!(!file.reload(), "comments alone do not notify");
        assert!(!file.reload());
    }

    #[test]
    fn validation_lines_follow_the_complete_key_path() {
        let text =
            "[overrides.superhuman]\ncompose = [\"c\"]\n[overrides.gmail]\ncompose = [\"bad\"]\n";
        assert_eq!(line_of_key(text, "overrides.gmail.compose"), Some(4));
        assert_eq!(
            line_of_key("overrides.gmail.compose = []\n", "overrides.gmail.compose"),
            Some(1)
        );
        assert_eq!(line_of_key(text, "overrides.outlook.compose"), None);
    }

    #[test]
    fn a_failed_save_keeps_the_new_defaults_pending_for_reload() {
        let (_dir, path) = setup(Some("undoSeconds = 30\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        fs::write(&path, "undoSeconds = 300\n").expect("outside edit");
        assert_eq!(file.update(Clone::clone), Err(ConfigError::FileInvalid));
        assert_eq!(file.current().undo_seconds, 10);
        assert!(file.reload(), "the caller must apply the new defaults");
        assert!(!file.reload());
        fs::write(&path, "undoSeconds = 20\n").expect("repair");
        assert!(file.reload());
        file.update(Clone::clone).expect("save");
        assert!(!file.reload(), "internal saves do not notify");
    }

    #[test]
    fn a_missing_path_that_becomes_a_directory_is_reported() {
        let (_dir, path) = setup(None);
        let file = ConfigFile::<Sample>::open(path.clone());
        fs::create_dir(&path).expect("directory");
        assert!(file.reload());
        assert_eq!(file.status().problem, Some(ConfigProblem::Unreadable));
    }

    #[test]
    fn a_read_failure_has_no_independently_sampled_stamp_and_is_retried() {
        let (_dir, path) = setup(None);
        fs::write(&path, [255]).expect("invalid UTF-8");
        let file = ConfigFile::<Sample>::open(path.clone());
        assert!(locked(&file.snapshot).stamp.is_none());
        fs::write(&path, "theme = \"dark\"\n").expect("repair");
        assert!(file.reload());
        assert_eq!(file.current().theme, "dark");
    }

    #[test]
    fn a_snapshot_pairs_the_value_and_status_of_one_look() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        let (value, status) = file.snapshot();
        assert_eq!(value.theme, "dark");
        assert_eq!(status, ConfigStatus::default());

        fs::write(&path, "theme = \n").expect("break");
        assert!(file.reload());
        let (value, status) = file.snapshot();
        assert_eq!(
            value,
            Sample::default(),
            "the defaults, with the problem that caused them"
        );
        assert!(status.problem.is_some());
    }

    #[test]
    fn a_missing_file_runs_on_the_defaults_and_is_not_a_problem() {
        let (_dir, path) = setup(None);
        let file = ConfigFile::<Sample>::open(path.clone());
        assert_eq!(file.current(), Sample::default());
        assert_eq!(file.status(), ConfigStatus::default());
        assert!(!path.exists(), "opening never writes");
    }

    #[test]
    fn the_default_file_is_written_once_and_never_over_a_person_s_file() {
        let (_dir, path) = setup(None);
        let file = ConfigFile::<Sample>::open(path.clone());
        file.create_missing();
        assert_eq!(on_disk(&path), Sample::TEMPLATE);
        assert_eq!(file.status(), ConfigStatus::default());

        fs::write(&path, "theme = \"dark\"\n").expect("edit");
        file.create_missing();
        assert_eq!(on_disk(&path), "theme = \"dark\"\n");
    }

    #[cfg(unix)]
    #[test]
    fn a_default_file_that_cannot_be_written_is_reported_and_a_later_save_creates_it() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TestDirectory::new();
        let locked_dir = dir.path().join("locked");
        fs::create_dir(&locked_dir).expect("fixture");
        fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o500)).expect("chmod");
        // A process that ignores permissions (root) cannot show the refusal.
        if fs::write(locked_dir.join("probe"), "x").is_ok() {
            return;
        }
        let path = locked_dir.join("config.toml");
        let file = ConfigFile::<Sample>::open(path.clone());
        file.create_missing();
        assert_eq!(file.status().problem, Some(ConfigProblem::NotCreated));
        assert_eq!(file.current(), Sample::default());

        fs::set_permissions(&locked_dir, fs::Permissions::from_mode(0o700)).expect("chmod");
        file.update(|value| Sample {
            theme: "dark".into(),
            ..value.clone()
        })
        .expect("a save creates the file");
        assert_eq!(file.status(), ConfigStatus::default());
        assert!(on_disk(&path).contains("theme = \"dark\""));
    }

    #[test]
    fn a_valid_file_is_read_with_the_defaults_filling_what_it_leaves_out() {
        let (_dir, path) = setup(Some("# mine\ntheme = \"dark\"\nfolded = [5, 2]\n"));
        let file = ConfigFile::<Sample>::open(path);
        assert_eq!(
            file.current(),
            Sample {
                theme: "dark".into(),
                folded: vec![2, 5],
                ..Sample::default()
            }
        );
        assert_eq!(
            file.status(),
            ConfigStatus::default().with_ignored(&["folded"])
        );
    }

    impl ConfigStatus {
        fn with_ignored(mut self, keys: &[&str]) -> Self {
            self.ignored_keys = keys.iter().map(|key| (*key).to_owned()).collect();
            self
        }
    }

    #[test]
    fn a_save_edits_only_what_changed_and_keeps_comments_and_unknown_keys() {
        let (_dir, path) = setup(Some(
            "# my settings\ntheme   = \"light\" # bright\nundoSeconds = 1_0\nextra = 1\n",
        ));
        let file = ConfigFile::<Sample>::open(path.clone());
        file.update(|value| Sample {
            theme: "dark".into(),
            ..value.clone()
        })
        .expect("save");
        assert_eq!(
            on_disk(&path),
            "# my settings\ntheme   = \"dark\" # bright\nundoSeconds = 1_0\nextra = 1\n"
        );
        assert_eq!(file.current().theme, "dark");
        assert_eq!(file.status().ignored_keys, vec!["extra"]);
    }

    #[test]
    fn a_short_file_stays_short_until_a_value_leaves_its_default() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        file.update(|value| Sample {
            theme: "light".into(),
            ..value.clone()
        })
        .expect("save");
        assert_eq!(on_disk(&path), "theme = \"light\"\n");

        file.update(|value| Sample {
            undo_seconds: 30,
            ..value.clone()
        })
        .expect("save");
        assert_eq!(on_disk(&path), "theme = \"light\"\nundoSeconds = 30\n");

        file.update(|value| Sample {
            undo_seconds: 10,
            ..value.clone()
        })
        .expect("save");
        assert_eq!(
            on_disk(&path),
            "theme = \"light\"\nundoSeconds = 10\n",
            "a key already in the file follows the value, even a default one"
        );
    }

    #[test]
    fn a_save_with_no_file_starts_from_the_default_file() {
        let (_dir, path) = setup(None);
        let file = ConfigFile::<Sample>::open(path.clone());
        file.update(|value| Sample {
            undo_seconds: 30,
            ..value.clone()
        })
        .expect("save");
        assert_eq!(
            on_disk(&path),
            "# Sample settings.\ntheme = \"system\" # system, light or dark\nundoSeconds = 30 # 0 to 60\n"
        );
    }

    #[test]
    fn values_outside_the_limits_are_refused_and_change_nothing() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        let result = file.update(|value| Sample {
            undo_seconds: 61,
            ..value.clone()
        });
        assert_eq!(result, Err(ConfigError::Invalid));
        assert_eq!(on_disk(&path), "theme = \"dark\"\n");
        assert_eq!(file.current().undo_seconds, 10);
    }

    #[test]
    fn an_invalid_file_runs_on_the_defaults_names_the_problem_and_refuses_saves() {
        for (text, expected) in [
            (
                "theme = \"dark\"\nundoSeconds = = 3\n",
                ConfigProblem::Syntax { line: Some(2) },
            ),
            (
                "\ntheme = 7\n",
                ConfigProblem::InvalidValue {
                    key: None,
                    line: Some(2),
                },
            ),
            (
                "theme = \"dark\"\nundoSeconds = 99\n",
                ConfigProblem::InvalidValue {
                    key: Some("undoSeconds".into()),
                    line: Some(2),
                },
            ),
        ] {
            let (_dir, path) = setup(Some(text));
            let file = ConfigFile::<Sample>::open(path.clone());
            assert_eq!(file.current(), Sample::default(), "{text}");
            assert_eq!(file.status().problem, Some(expected), "{text}");
            let result = file.update(|value| value.clone());
            assert_eq!(result, Err(ConfigError::FileInvalid), "{text}");
            assert_eq!(on_disk(&path), text, "the file is never overwritten");
        }
    }

    #[test]
    fn an_unreadable_oversized_or_misencoded_file_is_a_problem_too() {
        let (dir, path) = setup(None);
        fs::write(&path, vec![b'x'; file::MAX_BYTES + 1]).expect("fixture");
        assert_eq!(
            ConfigFile::<Sample>::open(path.clone()).status().problem,
            Some(ConfigProblem::TooLarge)
        );
        fs::write(&path, [255]).expect("fixture");
        assert_eq!(
            ConfigFile::<Sample>::open(path.clone()).status().problem,
            Some(ConfigProblem::NotUtf8)
        );
        let folder = dir.path().join("folder");
        fs::create_dir(&folder).expect("fixture");
        assert_eq!(
            ConfigFile::<Sample>::open(folder).status().problem,
            Some(ConfigProblem::Unreadable)
        );
    }

    #[test]
    fn an_outside_edit_is_noticed_once_and_our_own_save_is_not() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        assert!(!file.reload(), "nothing changed");

        file.update(|value| Sample {
            undo_seconds: 20,
            ..value.clone()
        })
        .expect("save");
        assert!(!file.reload(), "our own save is not an outside change");

        fs::write(&path, "theme = \"light\"\nundoSeconds = 20\n# longer\n").expect("outside edit");
        assert!(file.reload());
        assert_eq!(file.current().theme, "light");
        assert!(!file.reload(), "already taken in");

        fs::write(
            &path,
            "theme = \"light\"  \nundoSeconds = 20\n# longer still\n",
        )
        .expect("a comment-only edit");
        assert!(
            !file.reload(),
            "the value did not change, so nothing to tell"
        );
    }

    #[test]
    fn an_outside_edit_can_break_and_repair_the_file() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        fs::write(&path, "theme = \n").expect("break");
        assert!(file.reload());
        assert!(file.status().problem.is_some());
        assert_eq!(file.current(), Sample::default());

        fs::write(&path, "theme = \"light\"\n").expect("repair");
        assert!(file.reload());
        assert_eq!(file.status(), ConfigStatus::default());
        assert_eq!(file.current().theme, "light");

        fs::remove_file(&path).expect("delete");
        assert!(file.reload());
        assert_eq!(file.current(), Sample::default());
        assert_eq!(file.status(), ConfigStatus::default());
    }

    #[test]
    fn a_save_keeps_an_edit_made_since_the_last_look() {
        let (_dir, path) = setup(Some("theme = \"dark\"\nundoSeconds = 5\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        fs::write(&path, "theme = \"dark\"\nundoSeconds = 7\n").expect("outside edit");
        file.update(|value| Sample {
            theme: "light".into(),
            ..value.clone()
        })
        .expect("save");
        assert_eq!(on_disk(&path), "theme = \"light\"\nundoSeconds = 7\n");
        assert_eq!(file.current().undo_seconds, 7);
    }

    #[test]
    fn a_save_is_refused_when_the_file_broke_since_the_last_look() {
        let (_dir, path) = setup(Some("theme = \"dark\"\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        fs::write(&path, "theme = oops\n").expect("outside edit");
        assert_eq!(
            file.update(|value| value.clone()),
            Err(ConfigError::FileInvalid)
        );
        assert_eq!(on_disk(&path), "theme = oops\n");
        assert!(file.status().problem.is_some(), "the status caught up");
    }

    #[test]
    fn a_reset_keeps_a_backup_and_restores_the_default_file() {
        let (dir, path) = setup(Some("theme = oops\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        file.reset().expect("reset");
        assert_eq!(on_disk(&path), Sample::TEMPLATE);
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.bak")).expect("backup"),
            "theme = oops\n"
        );
        assert_eq!(file.status(), ConfigStatus::default());
        assert_eq!(file.current(), Sample::default());
        file.update(|value| Sample {
            theme: "dark".into(),
            ..value.clone()
        })
        .expect("saves work again");
    }

    #[test]
    fn a_reset_that_runs_again_keeps_the_copy_of_the_original() {
        let (dir, path) = setup(Some("theme = oops\n"));
        let file = ConfigFile::<Sample>::open(path.clone());
        file.reset().expect("reset");
        // After an uncertain commit the caller tries again; the default file is in place.
        file.reset().expect("reset again");
        assert_eq!(on_disk(&path), Sample::TEMPLATE);
        assert_eq!(
            fs::read_to_string(dir.path().join("config.toml.bak")).expect("backup"),
            "theme = oops\n",
            "the copy still holds the person's file, not the default"
        );
    }

    #[test]
    fn a_reset_fails_without_touching_the_file_when_it_cannot_be_backed_up() {
        let (_dir, path) = setup(None);
        fs::write(&path, vec![b'x'; file::MAX_BACKUP_BYTES + 1]).expect("fixture");
        let file = ConfigFile::<Sample>::open(path.clone());
        assert_eq!(file.reset(), Err(ConfigError::TooLarge));
        assert_eq!(
            fs::metadata(&path).expect("file").len(),
            (file::MAX_BACKUP_BYTES + 1) as u64
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_symlinked_file_is_read_saved_and_kept_as_a_link() {
        let dir = TestDirectory::new();
        let target = dir.path().join("repository.toml");
        fs::write(&target, "# kept\ntheme = \"dark\"\n").expect("fixture");
        let link = dir.path().join("config.toml");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let file = ConfigFile::<Sample>::open(link.clone());
        assert_eq!(file.current().theme, "dark");
        file.update(|value| Sample {
            theme: "light".into(),
            ..value.clone()
        })
        .expect("save");
        assert!(
            fs::symlink_metadata(&link)
                .expect("link")
                .file_type()
                .is_symlink()
        );
        assert_eq!(on_disk(&target), "# kept\ntheme = \"light\"\n");
    }

    #[test]
    fn a_none_is_not_written_and_a_list_is_kept_sorted() {
        let (_dir, path) = setup(Some("folded = [9, 1]\n"));
        let file = ConfigFile::<Sample>::open(path);
        assert_eq!(file.current().folded, vec![1, 9]);
        file.update(|value| Sample {
            account: None,
            ..value.clone()
        })
        .expect("a None serializes as nothing");
    }
}
