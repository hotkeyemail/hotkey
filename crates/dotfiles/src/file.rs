//! One bounded configuration file, read and replaced atomically.
//!
//! A symlink at the path is followed to a regular file, and a write replaces that
//! target, so a link managed by stow or chezmoi stays a link. Only regular files are
//! accepted: a directory, a FIFO or a dangling link is [`FileError::Unavailable`].
use std::{
    fmt,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::SystemTime,
};

/// The most bytes a configuration file may hold, read or written.
pub const MAX_BYTES: usize = 64 * 1024;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileError {
    /// The path is not a readable regular file or a link to one.
    Unavailable,
    TooLarge,
    InvalidEncoding,
    WriteFailed,
    /// The rename succeeded but synchronizing the directory failed: the new contents may
    /// or may not survive a crash, so read the file again to reconcile.
    CommitUncertain,
}

impl fmt::Display for FileError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the file is not a readable regular file",
            Self::TooLarge => "the file is larger than the allowed size",
            Self::InvalidEncoding => "the file is not valid UTF-8",
            Self::WriteFailed => "the file could not be written",
            Self::CommitUncertain => "the file was replaced but could not be synchronized",
        })
    }
}

impl std::error::Error for FileError {}

/// What a file looked like when it was read or written. A later stamp that differs
/// means something else changed the file in between.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    modified: Option<SystemTime>,
    len: u64,
}

impl FileStamp {
    fn of(metadata: &fs::Metadata) -> Self {
        Self {
            modified: metadata.modified().ok(),
            len: metadata.len(),
        }
    }
}

/// A file's text and the stamp it had when that text was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contents {
    pub text: String,
    pub stamp: FileStamp,
}

/// The file a path names: itself, or the target of a symlink.
fn resolve(path: &Path) -> Result<PathBuf, FileError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).map_err(|_| FileError::Unavailable)
        }
        Ok(_) => Ok(path.to_path_buf()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(path.to_path_buf()),
        Err(_) => Err(FileError::Unavailable),
    }
}

/// The metadata of a regular file, or `None` when there is no file yet.
fn regular_file(target: &Path) -> Result<Option<fs::Metadata>, FileError> {
    match fs::metadata(target) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata)),
        Ok(_) => Err(FileError::Unavailable),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(FileError::Unavailable),
    }
}

/// The stamp of the file at `path`, or `None` when it does not exist.
///
/// # Errors
///
/// [`FileError::Unavailable`] when the path is not a regular file or a link to one.
pub fn stamp(path: &Path) -> Result<Option<FileStamp>, FileError> {
    let target = resolve(path)?;
    Ok(regular_file(&target)?.map(|metadata| FileStamp::of(&metadata)))
}

/// Reads the file at `path`, or `None` when it does not exist.
///
/// # Errors
///
/// [`FileError::Unavailable`] when the path is not a readable regular file or a link to
/// one, [`FileError::TooLarge`] past [`MAX_BYTES`] and [`FileError::InvalidEncoding`]
/// when the bytes are not UTF-8.
pub fn read(path: &Path) -> Result<Option<Contents>, FileError> {
    let target = resolve(path)?;
    if regular_file(&target)?.is_none() {
        return Ok(None);
    }
    let file = File::open(&target).map_err(|_| FileError::Unavailable)?;
    let metadata = file.metadata().map_err(|_| FileError::Unavailable)?;
    let mut bytes = Vec::new();
    file.take(MAX_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FileError::Unavailable)?;
    if bytes.len() > MAX_BYTES {
        return Err(FileError::TooLarge);
    }
    let text = String::from_utf8(bytes).map_err(|_| FileError::InvalidEncoding)?;
    Ok(Some(Contents {
        text,
        stamp: FileStamp::of(&metadata),
    }))
}

/// Removes the temporary file unless it was renamed into place.
struct TemporaryFile(PathBuf);

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        // After a successful rename the path no longer exists, so this never removes
        // the committed file. A failed cleanup leaves one bounded, unreferenced file.
        let _ = fs::remove_file(&self.0);
    }
}

/// Replaces the file at `path` with `contents`, creating the directory when needed.
/// A new file is private to the owner; a replaced file keeps its permissions.
///
/// # Errors
///
/// [`FileError::TooLarge`] past [`MAX_BYTES`], [`FileError::Unavailable`] when the path
/// is not a regular file or a link to one, [`FileError::WriteFailed`] when the
/// filesystem refuses, and [`FileError::CommitUncertain`] when the directory could not
/// be synchronized after the rename.
pub fn write(path: &Path, contents: &str) -> Result<FileStamp, FileError> {
    write_bytes(path, contents.as_bytes(), MAX_BYTES, true)
}

/// The most bytes [`backup`] copies. A file the app refused for its size may still be
/// worth keeping, so this is larger than [`MAX_BYTES`].
pub const MAX_BACKUP_BYTES: usize = 1024 * 1024;

/// Copies the file at `path` to a sibling named `<file name>.bak`, replacing an earlier
/// copy, and says whether there was a file to copy. The copy is made before a reset
/// overwrites a file the person wrote by hand, so it does not require UTF-8.
///
/// # Errors
///
/// [`FileError::Unavailable`] when the path is not a regular file or a link to one,
/// [`FileError::TooLarge`] past [`MAX_BACKUP_BYTES`], and the failures of [`write`].
pub fn backup(path: &Path) -> Result<bool, FileError> {
    let target = resolve(path)?;
    if regular_file(&target)?.is_none() {
        return Ok(false);
    }
    let mut bytes = Vec::new();
    File::open(&target)
        .map_err(|_| FileError::Unavailable)?
        .take(MAX_BACKUP_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| FileError::Unavailable)?;
    let name = path.file_name().ok_or(FileError::Unavailable)?;
    let mut copy_name = name.to_os_string();
    copy_name.push(".bak");
    let destination = path.with_file_name(copy_name);
    if fs::symlink_metadata(&destination).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err(FileError::Unavailable);
    }
    if destination.exists() {
        let source = fs::canonicalize(&target).map_err(|_| FileError::Unavailable)?;
        let backup = fs::canonicalize(&destination).map_err(|_| FileError::Unavailable)?;
        if source == backup {
            return Err(FileError::Unavailable);
        }
    }
    // Never resolve the backup destination: a racing symlink is replaced by rename,
    // rather than followed back into the source.
    write_bytes(&destination, &bytes, MAX_BACKUP_BYTES, false).map(|_| true)
}

fn write_bytes(
    path: &Path,
    contents: &[u8],
    limit: usize,
    follow_links: bool,
) -> Result<FileStamp, FileError> {
    if contents.len() > limit {
        return Err(FileError::TooLarge);
    }
    let target = if follow_links {
        resolve(path)?
    } else {
        path.to_path_buf()
    };
    let existing = regular_file(&target)?;
    let directory = target.parent().ok_or(FileError::Unavailable)?;
    let name = target.file_name().ok_or(FileError::Unavailable)?;
    fs::create_dir_all(directory).map_err(|_| FileError::WriteFailed)?;
    // Persist the directory's own entry as well as the file replacement.
    #[cfg(unix)]
    if let Some(parent) = directory.parent() {
        File::open(parent)
            .and_then(|file| file.sync_all())
            .map_err(|_| FileError::WriteFailed)?;
    }
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temporary = TemporaryFile(directory.join(format!(
        ".{}.{}-{sequence}.tmp",
        name.to_string_lossy(),
        std::process::id()
    )));
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary.0)
        .map_err(|_| FileError::WriteFailed)?;
    if let Some(metadata) = &existing {
        file.set_permissions(metadata.permissions())
            .map_err(|_| FileError::WriteFailed)?;
    }
    file.write_all(contents)
        .and_then(|()| file.sync_all())
        .map_err(|_| FileError::WriteFailed)?;
    // Renaming keeps the modified time, so this is the stamp of the committed file.
    let stamp = FileStamp::of(&file.metadata().map_err(|_| FileError::WriteFailed)?);
    drop(file);
    fs::rename(&temporary.0, &target).map_err(|_| FileError::WriteFailed)?;
    #[cfg(unix)]
    File::open(directory)
        .and_then(|file| file.sync_all())
        .map_err(|_| FileError::CommitUncertain)?;
    Ok(stamp)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestDirectory;

    fn text(path: &Path) -> Option<String> {
        read(path).expect("read").map(|contents| contents.text)
    }

    #[cfg(unix)]
    #[test]
    fn a_config_symlink_target_cannot_double_as_its_backup() {
        let dir = TestDirectory::new();
        let source = dir.path().join("config.toml");
        let target = dir.path().join("config.toml.bak");
        fs::write(&target, "original").expect("fixture");
        std::os::unix::fs::symlink(&target, &source).expect("config link");
        assert_eq!(backup(&source), Err(FileError::Unavailable));
        assert_eq!(text(&source).as_deref(), Some("original"));
        assert_eq!(text(&target).as_deref(), Some("original"));
        assert!(
            fs::symlink_metadata(&source)
                .expect("metadata")
                .file_type()
                .is_symlink()
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_backup_symlink_cannot_redirect_the_backup_into_the_source() {
        let dir = TestDirectory::new();
        let source = dir.path().join("config.toml");
        let backup_path = dir.path().join("config.toml.bak");
        fs::write(&source, "original").expect("fixture");
        std::os::unix::fs::symlink(&source, &backup_path).expect("link");
        assert_eq!(backup(&source), Err(FileError::Unavailable));
        assert_eq!(text(&source).as_deref(), Some("original"));
        fs::remove_file(&backup_path).expect("remove link");
        fs::write(&backup_path, "old backup").expect("regular backup");
        assert_eq!(backup(&source), Ok(true));
        assert_eq!(text(&backup_path).as_deref(), Some("original"));
    }

    #[test]
    fn a_missing_file_reads_as_none_and_replacement_roundtrips() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config/config.toml");
        assert_eq!(read(&path), Ok(None));
        assert_eq!(stamp(&path), Ok(None));
        write(&path, "version = 1\n").expect("initial write");
        assert_eq!(text(&path).as_deref(), Some("version = 1\n"));
        write(&path, "version = 2\n").expect("replacement write");
        assert_eq!(text(&path).as_deref(), Some("version = 2\n"));
        let entries = fs::read_dir(path.parent().expect("parent"))
            .expect("entries")
            .count();
        assert_eq!(entries, 1, "no temporary file is left behind");
    }

    #[test]
    fn an_oversized_write_leaves_the_existing_file_and_an_oversized_read_is_refused() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        write(&path, "original").expect("initial write");
        assert_eq!(
            write(&path, &"x".repeat(MAX_BYTES + 1)),
            Err(FileError::TooLarge)
        );
        assert_eq!(text(&path).as_deref(), Some("original"));
        fs::write(&path, vec![b'x'; MAX_BYTES + 1]).expect("oversized fixture");
        assert_eq!(read(&path), Err(FileError::TooLarge));
        fs::write(&path, vec![b'x'; MAX_BYTES]).expect("limit fixture");
        assert!(read(&path).is_ok(), "exactly the limit is accepted");
    }

    #[test]
    fn bad_encoding_and_a_directory_that_is_a_file_are_visible() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        fs::write(&path, [255]).expect("corrupt fixture");
        assert_eq!(read(&path), Err(FileError::InvalidEncoding));
        let blocked = dir.path().join("blocked");
        fs::write(&blocked, "file").expect("blocking fixture");
        assert_eq!(
            write(&blocked.join("config.toml"), "new"),
            Err(FileError::Unavailable)
        );
    }

    #[test]
    fn a_directory_at_the_path_is_not_a_file() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        fs::create_dir(&path).expect("directory fixture");
        assert_eq!(read(&path), Err(FileError::Unavailable));
        assert_eq!(stamp(&path), Err(FileError::Unavailable));
        assert_eq!(write(&path, "new"), Err(FileError::Unavailable));
    }

    #[test]
    fn the_stamp_changes_when_the_file_does() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        let written = write(&path, "one").expect("write");
        assert_eq!(stamp(&path), Ok(Some(written)));
        assert_eq!(read(&path).expect("read").map(|c| c.stamp), Some(written));
        fs::write(&path, "longer contents").expect("outside edit");
        assert_ne!(stamp(&path), Ok(Some(written)));
    }

    #[test]
    fn a_backup_copies_any_bytes_beside_the_file_and_replaces_an_older_copy() {
        let dir = TestDirectory::new();
        let path = dir.path().join("config.toml");
        assert_eq!(backup(&path), Ok(false), "nothing to copy");
        fs::write(&path, [255, 0, 1]).expect("not UTF-8");
        assert_eq!(backup(&path), Ok(true));
        let copy = dir.path().join("config.toml.bak");
        assert_eq!(fs::read(&copy).expect("backup"), vec![255, 0, 1]);
        fs::write(&path, "newer").expect("edit");
        assert_eq!(backup(&path), Ok(true));
        assert_eq!(fs::read_to_string(&copy).expect("backup"), "newer");
        fs::write(&path, vec![b'x'; MAX_BACKUP_BYTES + 1]).expect("huge");
        assert_eq!(backup(&path), Err(FileError::TooLarge));
        assert_eq!(fs::read_to_string(&copy).expect("backup"), "newer");
    }

    #[cfg(unix)]
    mod unix {
        use std::os::unix::fs::{PermissionsExt, symlink};

        use super::*;

        #[test]
        fn a_symlink_is_followed_and_survives_a_write() {
            let dir = TestDirectory::new();
            let repository = dir.path().join("repository");
            fs::create_dir(&repository).expect("repository");
            let target = repository.join("config.toml");
            fs::write(&target, "before").expect("target fixture");
            let link = dir.path().join("config.toml");
            symlink(&target, &link).expect("symlink fixture");

            assert_eq!(text(&link).as_deref(), Some("before"));
            write(&link, "after").expect("write through the link");

            assert!(
                fs::symlink_metadata(&link)
                    .expect("link")
                    .file_type()
                    .is_symlink(),
                "the link is still a link"
            );
            assert_eq!(fs::read_to_string(&target).expect("target"), "after");
            let entries = fs::read_dir(&repository).expect("entries").count();
            assert_eq!(entries, 1, "the temporary file sat next to the target");
        }

        #[test]
        fn a_dangling_link_and_a_link_to_a_directory_are_refused() {
            let dir = TestDirectory::new();
            let dangling = dir.path().join("dangling.toml");
            symlink(dir.path().join("missing.toml"), &dangling).expect("symlink fixture");
            assert_eq!(read(&dangling), Err(FileError::Unavailable));
            assert_eq!(write(&dangling, "new"), Err(FileError::Unavailable));
            assert!(!dir.path().join("missing.toml").exists());

            let folder = dir.path().join("folder");
            fs::create_dir(&folder).expect("directory fixture");
            let to_folder = dir.path().join("to-folder.toml");
            symlink(&folder, &to_folder).expect("symlink fixture");
            assert_eq!(read(&to_folder), Err(FileError::Unavailable));
        }

        #[test]
        fn a_directory_the_filesystem_refuses_is_a_failed_write() {
            let dir = TestDirectory::new();
            let locked = dir.path().join("locked");
            fs::create_dir(&locked).expect("directory fixture");
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).expect("chmod");
            // A process that ignores permissions (root) cannot show the refusal.
            let refused = fs::write(locked.join("probe"), "x").is_err();
            let result = write(&locked.join("config.toml"), "new");
            fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).expect("chmod");
            if refused {
                assert_eq!(result, Err(FileError::WriteFailed));
            }
        }

        #[test]
        fn a_new_file_is_private_and_a_replaced_file_keeps_its_permissions() {
            let dir = TestDirectory::new();
            let path = dir.path().join("config.toml");
            write(&path, "new").expect("create");
            let mode = |path: &Path| fs::metadata(path).expect("metadata").permissions().mode();
            assert_eq!(mode(&path) & 0o777, 0o600);
            fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).expect("chmod");
            write(&path, "replaced").expect("replace");
            assert_eq!(mode(&path) & 0o777, 0o644);
        }
    }
}
