//! The settings a person can change: the interface choices and the engine settings,
//! with the limits this crate enforces. A front end reads and writes them through the
//! [`PreferencesStore`]; it never decides what is acceptable.
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{
    config::{ConfigSchema, InvalidValue},
    document::{Entry, Kind},
};

mod state;
mod store;

pub use store::{PreferencesError, PreferencesStore};

/// The engine's defaults and caps, in whole seconds. The desktop app pins each to the
/// engine's own constant in a test, so this crate does not depend on the engine.
pub const DEFAULT_UNDO_WINDOW_SECONDS: u32 = 10;
/// The longest undo window; a longer wait would be a scheduled send.
pub const MAX_UNDO_WINDOW_SECONDS: u32 = 60;
pub const DEFAULT_POLL_INTERVAL_SECONDS: u32 = 60;
pub const DEFAULT_UNCERTAIN_RECHECK_SECONDS: u32 = 60;
pub const DEFAULT_DRAFT_PUSH_DELAY_SECONDS: u32 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// Installation-owned update track, kept in state.json across artifact promotion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Nightly,
}
impl UpdateChannel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Stable => "stable",
            Self::Nightly => "nightly",
        }
    }
}

/// Which on-device model backend runs, when the feature is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum AiBackend {
    /// The operating system's own model where it has one.
    #[default]
    Auto,
    Apple,
    /// A model served on this computer through an OpenAI-compatible endpoint.
    OpenAiCompatible,
}

/// The longest endpoint, in bytes.
pub const MAX_AI_ENDPOINT_BYTES: usize = 256;
/// The longest model name, in bytes.
pub const MAX_AI_MODEL_BYTES: usize = 128;
pub const DEFAULT_AI_BUDGET_SECONDS: u32 = 8;
/// The longest fingerprint kept for the verified model, in bytes.
pub const MAX_AI_VERIFIED_BYTES: usize = 512;

fn is_plain_text(text: &str, limit: usize) -> bool {
    text.len() <= limit && !text.chars().any(char::is_control)
}

/// The most remembered open folders kept.
pub const MAX_EXPANDED_FOLDERS: usize = 512;
/// The longest remembered folder path, in bytes.
pub const MAX_FOLDER_PATH_BYTES: usize = 1024;

/// A folder of an account's label tree the person left open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExpandedFolder {
    pub account_id: u32,
    pub path: String,
}

/// Whether `path` can name a folder: non-empty, bounded, and no control characters.
pub fn is_folder_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= MAX_FOLDER_PATH_BYTES && !path.chars().any(char::is_control)
}

/// An inclusive range of whole seconds a setting may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct SecondsRange {
    pub min: u32,
    pub max: u32,
}

impl SecondsRange {
    fn contains(self, seconds: u32) -> bool {
        (self.min..=self.max).contains(&seconds)
    }
}

/// The accepted range of every engine setting, sent to the interface so it only
/// offers values the store will accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct PreferenceLimits {
    pub undo_window: SecondsRange,
    pub poll_interval: SecondsRange,
    pub uncertain_recheck_interval: SecondsRange,
    pub draft_push_delay: SecondsRange,
    pub ai_budget: SecondsRange,
}

impl PreferenceLimits {
    pub fn current() -> Self {
        Self {
            undo_window: SecondsRange {
                min: 0,
                max: MAX_UNDO_WINDOW_SECONDS,
            },
            // Polling a provider more often than every 15 seconds risks its rate limits.
            poll_interval: SecondsRange { min: 15, max: 3600 },
            uncertain_recheck_interval: SecondsRange { min: 15, max: 3600 },
            draft_push_delay: SecondsRange { min: 1, max: 300 },
            ai_budget: SecondsRange { min: 1, max: 60 },
        }
    }
}

/// Every setting, read from `config.toml`, plus the two pieces of machine-local state
/// that `state.json` holds. A key missing from the file takes its default, so a short
/// hand-written file is enough; a key the file has that this struct does not name is
/// ignored and reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub version: u8,
    pub theme: Theme,
    /// A denser message list.
    pub compact: bool,
    /// Optional interface movement. The system's reduced-motion setting still wins.
    pub animations: bool,
    /// Debug builds only: frame rate readout in the reader.
    pub performance_metrics: bool,
    /// Debug builds only: live account and worker state.
    pub sync_inspector: bool,
    /// Remote message resources are independently controlled in the isolated frame.
    pub remote_images: bool,
    pub remote_styles: bool,
    /// Look up a sender's logo from the Glyphs service. The service learns the domain of
    /// the sender and nothing else, so this is on by default but can be turned off.
    pub sender_logos: bool,
    /// Receive Gmail change hints from the Hotkey relay when the build offers one. The
    /// relay operator can see which mailboxes receive mail and when, never its content.
    pub relay_push: bool,
    /// Opt-in generic incoming-mail alerts while the app is running.
    pub mail_notifications: bool,
    /// Let an on-device model read the selected conversation's newest message to suggest
    /// the next action. Nothing leaves the computer.
    pub ai_enabled: bool,
    pub ai_backend: AiBackend,
    /// Where a local OpenAI-compatible server listens. Only used by that backend and
    /// only loopback addresses are ever contacted.
    pub ai_endpoint: String,
    pub ai_model: String,
    /// How long a request to the local endpoint may take. The operating system's model
    /// has its own fixed budget.
    pub ai_budget_seconds: u32,
    /// Download verified official updates silently; installation always requires consent.
    pub automatic_update_downloads: bool,
    pub undo_window_seconds: u32,
    pub poll_interval_seconds: u32,
    pub uncertain_recheck_seconds: u32,
    pub draft_push_delay_seconds: u32,
    /// Open folders of the label tree. Machine-local state, never in `config.toml`.
    #[serde(deserialize_with = "ignore_machine_state")]
    #[cfg_attr(feature = "specta", specta(type = Vec<ExpandedFolder>))]
    pub expanded_folders: Vec<ExpandedFolder>,
    /// The account the person last had open, so the next launch starts there.
    /// Machine-local state, never in `config.toml`: only opening an account changes it,
    /// and saving the settings never does.
    #[serde(deserialize_with = "ignore_machine_state")]
    #[cfg_attr(feature = "specta", specta(type = Option<u32>))]
    pub last_viewed_account_id: Option<u32>,
}

// These fields are output-only on IPC. Neither a settings submission nor TOML may
// set them; their dedicated state commands are the only writers.
fn ignore_machine_state<'de, D: serde::Deserializer<'de>, T: Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    let _ = serde::de::IgnoredAny::deserialize(deserializer)?;
    Ok(T::default())
}

/// The keys `config.toml` holds. The two machine-local ones are not among them.
const KEYS: &[Entry] = &[
    Entry {
        key: "version",
        kind: Kind::Value,
    },
    Entry {
        key: "theme",
        kind: Kind::Value,
    },
    Entry {
        key: "compact",
        kind: Kind::Value,
    },
    Entry {
        key: "animations",
        kind: Kind::Value,
    },
    Entry {
        key: "performanceMetrics",
        kind: Kind::Value,
    },
    Entry {
        key: "syncInspector",
        kind: Kind::Value,
    },
    Entry {
        key: "remoteImages",
        kind: Kind::Value,
    },
    Entry {
        key: "remoteStyles",
        kind: Kind::Value,
    },
    Entry {
        key: "automaticUpdateDownloads",
        kind: Kind::Value,
    },
    Entry {
        key: "senderLogos",
        kind: Kind::Value,
    },
    Entry {
        key: "relayPush",
        kind: Kind::Value,
    },
    Entry {
        key: "mailNotifications",
        kind: Kind::Value,
    },
    Entry {
        key: "aiEnabled",
        kind: Kind::Value,
    },
    Entry {
        key: "aiBackend",
        kind: Kind::Value,
    },
    Entry {
        key: "aiEndpoint",
        kind: Kind::Value,
    },
    Entry {
        key: "aiModel",
        kind: Kind::Value,
    },
    Entry {
        key: "aiBudgetSeconds",
        kind: Kind::Value,
    },
    Entry {
        key: "undoWindowSeconds",
        kind: Kind::Value,
    },
    Entry {
        key: "pollIntervalSeconds",
        kind: Kind::Value,
    },
    Entry {
        key: "uncertainRecheckSeconds",
        kind: Kind::Value,
    },
    Entry {
        key: "draftPushDelaySeconds",
        kind: Kind::Value,
    },
];

impl ConfigSchema for Preferences {
    const KEYS: &'static [Entry] = KEYS;
    const TEMPLATE: &'static str = include_str!("../../templates/config.toml");

    fn validate(&self) -> Result<(), InvalidValue> {
        Preferences::validate(self)
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            version: 1,
            theme: Theme::System,
            compact: false,
            animations: true,
            performance_metrics: false,
            sync_inspector: false,
            remote_images: true,
            remote_styles: true,
            sender_logos: true,
            relay_push: true,
            mail_notifications: false,
            ai_enabled: true,
            ai_backend: AiBackend::Auto,
            ai_endpoint: String::new(),
            ai_model: String::new(),
            ai_budget_seconds: DEFAULT_AI_BUDGET_SECONDS,
            automatic_update_downloads: true,
            undo_window_seconds: DEFAULT_UNDO_WINDOW_SECONDS,
            poll_interval_seconds: DEFAULT_POLL_INTERVAL_SECONDS,
            uncertain_recheck_seconds: DEFAULT_UNCERTAIN_RECHECK_SECONDS,
            draft_push_delay_seconds: DEFAULT_DRAFT_PUSH_DELAY_SECONDS,
            expanded_folders: Vec::new(),
            last_viewed_account_id: None,
        }
    }
}

fn seconds(whole_seconds: u32) -> Duration {
    Duration::from_secs(u64::from(whole_seconds))
}

impl Preferences {
    /// Checks the schema version and every engine setting against its limits.
    ///
    /// # Errors
    ///
    /// The key of the first value outside its limits.
    pub fn validate(&self) -> Result<(), InvalidValue> {
        let limits = PreferenceLimits::current();
        let checks = [
            ("version", self.version == 1),
            (
                "undoWindowSeconds",
                limits.undo_window.contains(self.undo_window_seconds),
            ),
            (
                "pollIntervalSeconds",
                limits.poll_interval.contains(self.poll_interval_seconds),
            ),
            (
                "uncertainRecheckSeconds",
                limits
                    .uncertain_recheck_interval
                    .contains(self.uncertain_recheck_seconds),
            ),
            (
                "draftPushDelaySeconds",
                limits
                    .draft_push_delay
                    .contains(self.draft_push_delay_seconds),
            ),
            (
                "aiBudgetSeconds",
                limits.ai_budget.contains(self.ai_budget_seconds),
            ),
            (
                "aiEndpoint",
                is_plain_text(&self.ai_endpoint, MAX_AI_ENDPOINT_BYTES),
            ),
            ("aiModel", is_plain_text(&self.ai_model, MAX_AI_MODEL_BYTES)),
            (
                "expandedFolders",
                self.expanded_folders.len() <= MAX_EXPANDED_FOLDERS
                    && self
                        .expanded_folders
                        .iter()
                        .all(|folder| is_folder_path(&folder.path)),
            ),
        ];
        match checks.iter().find(|(_, accepted)| !accepted) {
            Some((key, _)) => Err(InvalidValue {
                key: (*key).to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// The undo window a newly sent message waits.
    pub fn undo_window(&self) -> Duration {
        seconds(self.undo_window_seconds)
    }

    /// How often a provider is polled for new mail.
    pub fn poll_interval(&self) -> Duration {
        seconds(self.poll_interval_seconds)
    }

    /// How long to wait before checking again whether an uncertain send went through.
    pub fn uncertain_recheck_interval(&self) -> Duration {
        seconds(self.uncertain_recheck_seconds)
    }

    /// How long a draft edit waits before it is uploaded to the provider.
    pub fn draft_push_delay(&self) -> Duration {
        seconds(self.draft_push_delay_seconds)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document;

    /// The keys that `state.json` holds instead of `config.toml`.
    const STATE_KEYS: [&str; 2] = ["expandedFolders", "lastViewedAccountId"];

    #[test]
    fn defaults_are_valid() {
        assert_eq!(Preferences::default().validate(), Ok(()));
    }

    /// A change that breaks one limit, and the key it should be reported under.
    type InvalidEdit = (&'static str, fn(&mut Preferences, PreferenceLimits));

    #[test]
    fn settings_outside_their_limits_are_rejected_by_key() {
        let limits = PreferenceLimits::current();
        let invalid_edits: [InvalidEdit; 12] = [
            ("undoWindowSeconds", |p, l| {
                p.undo_window_seconds = l.undo_window.max + 1;
            }),
            ("pollIntervalSeconds", |p, l| {
                p.poll_interval_seconds = l.poll_interval.min - 1;
            }),
            ("pollIntervalSeconds", |p, l| {
                p.poll_interval_seconds = l.poll_interval.max + 1;
            }),
            ("uncertainRecheckSeconds", |p, l| {
                p.uncertain_recheck_seconds = l.uncertain_recheck_interval.min - 1;
            }),
            ("draftPushDelaySeconds", |p, _| {
                p.draft_push_delay_seconds = 0
            }),
            ("draftPushDelaySeconds", |p, l| {
                p.draft_push_delay_seconds = l.draft_push_delay.max + 1;
            }),
            ("pollIntervalSeconds", |p, _| p.poll_interval_seconds = 0),
            ("version", |p, _| p.version = 2),
            ("aiBudgetSeconds", |p, _| p.ai_budget_seconds = 0),
            ("aiBudgetSeconds", |p, l| {
                p.ai_budget_seconds = l.ai_budget.max + 1;
            }),
            ("aiEndpoint", |p, _| {
                p.ai_endpoint = "http://127.0.0.1\n".into()
            }),
            ("aiModel", |p, _| {
                p.ai_model = "m".repeat(MAX_AI_MODEL_BYTES + 1)
            }),
        ];
        for (key, edit) in invalid_edits {
            let mut preferences = Preferences::default();
            edit(&mut preferences, limits);
            assert_eq!(
                preferences.validate(),
                Err(InvalidValue { key: key.into() })
            );
        }
    }

    #[test]
    fn the_undo_window_may_be_turned_off_and_never_exceeds_the_cap() {
        let with_undo_window = |undo_window_seconds| Preferences {
            undo_window_seconds,
            ..Preferences::default()
        };
        let cap = MAX_UNDO_WINDOW_SECONDS;
        assert_eq!(with_undo_window(0).validate(), Ok(()));
        assert_eq!(with_undo_window(cap).validate(), Ok(()));
        assert_eq!(
            with_undo_window(cap + 1).validate(),
            Err(InvalidValue {
                key: "undoWindowSeconds".into()
            })
        );
    }

    #[test]
    fn settings_are_read_back_as_durations() {
        let preferences = Preferences {
            undo_window_seconds: 30,
            poll_interval_seconds: 300,
            uncertain_recheck_seconds: 120,
            draft_push_delay_seconds: 20,
            ..Preferences::default()
        };
        assert_eq!(preferences.undo_window(), Duration::from_secs(30));
        assert_eq!(preferences.poll_interval(), Duration::from_secs(300));
        assert_eq!(
            preferences.uncertain_recheck_interval(),
            Duration::from_secs(120)
        );
        assert_eq!(preferences.draft_push_delay(), Duration::from_secs(20));
    }

    #[test]
    fn a_short_object_keeps_the_defaults_and_other_keys_are_ignored() {
        let restored: Preferences =
            serde_json::from_str(r#"{"compact":true,"somethingNew":1}"#).expect("valid");
        assert_eq!(
            restored,
            Preferences {
                compact: true,
                ..Preferences::default()
            }
        );
        assert!(serde_json::from_str::<Preferences>(r#"{"theme":"sepia"}"#).is_err());
        let valid = serde_json::to_value(Preferences::default()).expect("serialize");
        assert_eq!(valid["theme"], "system");
        assert_eq!(valid["undoWindowSeconds"], 10);
    }

    #[test]
    fn the_schema_names_every_key_of_the_struct_except_the_machine_state() {
        let serialized = serde_json::to_value(Preferences::default()).expect("serialize");
        let mut fields: Vec<&str> = serialized
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        let mut named: Vec<&str> = KEYS.iter().map(|entry| entry.key).collect();
        named.extend(STATE_KEYS);
        named.sort_unstable();
        assert_eq!(fields, named);
    }

    #[test]
    fn the_default_file_shows_every_setting_and_parses_to_the_defaults() {
        let template = Preferences::TEMPLATE;
        let read: Preferences = document::deserialize(template).expect("the template is valid");
        assert_eq!(read, Preferences::default());
        let parsed = document::parse(template).expect("the template is TOML");
        assert!(document::unknown_keys(&parsed, KEYS).is_empty());
        for entry in KEYS {
            assert!(
                template
                    .lines()
                    .any(|line| line.starts_with(&format!("{} =", entry.key))),
                "{} is shown",
                entry.key
            );
        }
        for key in STATE_KEYS {
            assert!(!template.contains(key), "{key} is not a setting");
        }
    }

    #[test]
    fn the_default_file_states_the_limits_the_store_enforces() {
        let limits = PreferenceLimits::current();
        for (key, range) in [
            ("undoWindowSeconds", limits.undo_window),
            ("pollIntervalSeconds", limits.poll_interval),
            ("draftPushDelaySeconds", limits.draft_push_delay),
        ] {
            let line = Preferences::TEMPLATE
                .lines()
                .find(|line| line.starts_with(&format!("{key} =")))
                .expect("setting is in the template");
            let text = format!("{}-{}", range.min, range.max);
            assert!(line.contains(&text), "{key}: {text}");
        }
        let recheck = limits.uncertain_recheck_interval;
        let text = format!("{}-{}", recheck.min, recheck.max);
        let line = Preferences::TEMPLATE
            .lines()
            .find(|line| line.starts_with("uncertainRecheckSeconds ="))
            .expect("recheck setting is in the template");
        assert!(line.contains(&text), "uncertainRecheckSeconds: {text}");
    }
}
