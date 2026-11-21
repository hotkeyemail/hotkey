//! Desktop preferences: the interface choices and the engine settings a person can
//! change, with the limits Rust enforces. The interface reads and writes them
//! through IPC; it never decides what is acceptable.
use std::time::Duration;

use hotkey_engine::{DEFAULT_UNDO_WINDOW, MAX_UNDO_WINDOW, SyncSettings};
use serde::{Deserialize, Serialize};
use specta::Type;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    System,
    Light,
    Dark,
}

/// How the sidebar lists mail: one section per account, or every account's folders merged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum SidebarLayout {
    #[default]
    Accounts,
    Grouped,
}

/// The most collapsed accounts remembered; a person has far fewer, and the cap keeps
/// the file bounded.
pub const MAX_COLLAPSED_ACCOUNTS: usize = 64;

/// The most label visibility overrides and remembered open folders kept. A person has
/// far fewer; the cap keeps the file bounded.
pub const MAX_LABEL_OVERRIDES: usize = 1024;
pub const MAX_EXPANDED_FOLDERS: usize = 512;
/// The longest remembered folder path, in bytes.
pub const MAX_FOLDER_PATH_BYTES: usize = 1024;

/// A person's choice to show or hide one label, against the default rule. Keyed by the
/// mailbox the engine keeps for the provider's label, so a rename keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct LabelVisibility {
    pub account_id: u32,
    pub mailbox_id: u32,
    pub shown: bool,
}

/// A folder of an account's label tree the person left open. Folders start closed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExpandedFolder {
    pub account_id: u32,
    pub path: String,
}

/// An inclusive range of whole seconds a setting may take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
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
/// offers values Rust will accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PreferenceLimits {
    pub undo_window: SecondsRange,
    pub poll_interval: SecondsRange,
    pub uncertain_recheck_interval: SecondsRange,
    pub draft_push_delay: SecondsRange,
}

impl PreferenceLimits {
    pub fn current() -> Self {
        Self {
            // The engine caps the undo window; a longer wait would be a scheduled send.
            undo_window: SecondsRange {
                min: 0,
                max: whole_seconds(MAX_UNDO_WINDOW),
            },
            // Polling a provider more often than every 15 seconds risks its rate limits.
            poll_interval: SecondsRange { min: 15, max: 3600 },
            uncertain_recheck_interval: SecondsRange { min: 15, max: 3600 },
            draft_push_delay: SecondsRange { min: 1, max: 300 },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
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
    #[serde(default = "enabled_by_default")]
    pub remote_images: bool,
    #[serde(default = "enabled_by_default")]
    pub remote_styles: bool,
    /// Opt-in generic incoming-mail alerts while the app is running.
    #[serde(default)]
    pub mail_notifications: bool,
    #[serde(default)]
    pub sidebar_layout: SidebarLayout,
    /// Accounts whose sidebar section is folded, sorted. Set by `set_account_collapsed`;
    /// saving the settings never changes it.
    #[serde(default)]
    pub collapsed_accounts: Vec<u32>,
    /// Labels the person chose to show or hide against the default rule. Set by
    /// `set_label_visibility`; saving the settings never changes it.
    #[serde(default)]
    pub label_visibility: Vec<LabelVisibility>,
    /// Open folders of the label tree. Set by `set_folder_expanded`; saving the
    /// settings never changes it.
    #[serde(default)]
    pub expanded_folders: Vec<ExpandedFolder>,
    pub undo_window_seconds: u32,
    pub poll_interval_seconds: u32,
    pub uncertain_recheck_seconds: u32,
    pub draft_push_delay_seconds: u32,
    /// The account the person last had open, so the next launch starts there. Set by
    /// `set_last_viewed_account`; saving the settings never changes it.
    #[serde(default)]
    pub last_viewed_account_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPreferences;

impl Default for Preferences {
    fn default() -> Self {
        let sync = SyncSettings::default();
        Self {
            version: 1,
            theme: Theme::System,
            compact: false,
            animations: true,
            performance_metrics: false,
            sync_inspector: false,
            remote_images: true,
            remote_styles: true,
            mail_notifications: false,
            sidebar_layout: SidebarLayout::default(),
            collapsed_accounts: Vec::new(),
            label_visibility: Vec::new(),
            expanded_folders: Vec::new(),
            undo_window_seconds: whole_seconds(DEFAULT_UNDO_WINDOW),
            poll_interval_seconds: whole_seconds(sync.poll_interval),
            uncertain_recheck_seconds: whole_seconds(sync.uncertain_recheck_interval),
            draft_push_delay_seconds: whole_seconds(sync.draft_push_delay),
            last_viewed_account_id: None,
        }
    }
}

fn enabled_by_default() -> bool {
    true
}

/// Whether `path` can name a folder: non-empty, bounded, and no control characters.
pub fn is_folder_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= MAX_FOLDER_PATH_BYTES && !path.chars().any(char::is_control)
}

fn whole_seconds(duration: Duration) -> u32 {
    u32::try_from(duration.as_secs()).unwrap_or(u32::MAX)
}

fn seconds(whole_seconds: u32) -> Duration {
    Duration::from_secs(u64::from(whole_seconds))
}

impl Preferences {
    /// Checks the schema version and every engine setting against its limits.
    pub fn validate(&self) -> Result<(), InvalidPreferences> {
        let limits = PreferenceLimits::current();
        let in_range = limits.undo_window.contains(self.undo_window_seconds)
            && limits.poll_interval.contains(self.poll_interval_seconds)
            && limits
                .uncertain_recheck_interval
                .contains(self.uncertain_recheck_seconds)
            && limits
                .draft_push_delay
                .contains(self.draft_push_delay_seconds);
        let remembered = self.collapsed_accounts.len() <= MAX_COLLAPSED_ACCOUNTS
            && self.label_visibility.len() <= MAX_LABEL_OVERRIDES
            && self.expanded_folders.len() <= MAX_EXPANDED_FOLDERS
            && self
                .expanded_folders
                .iter()
                .all(|folder| is_folder_path(&folder.path));
        if self.version == 1 && in_range && remembered {
            Ok(())
        } else {
            Err(InvalidPreferences)
        }
    }

    /// The undo window a newly sent message waits.
    pub fn undo_window(&self) -> Duration {
        seconds(self.undo_window_seconds)
    }

    /// The engine's synchronization settings with these preferences applied.
    pub fn sync_settings(&self) -> SyncSettings {
        SyncSettings {
            poll_interval: seconds(self.poll_interval_seconds),
            uncertain_recheck_interval: seconds(self.uncertain_recheck_seconds),
            draft_push_delay: seconds(self.draft_push_delay_seconds),
            ..SyncSettings::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_engine_and_are_valid() {
        let preferences = Preferences::default();
        assert_eq!(preferences.validate(), Ok(()));
        assert_eq!(preferences.undo_window(), DEFAULT_UNDO_WINDOW);
        assert_eq!(preferences.sync_settings(), SyncSettings::default());
    }

    #[test]
    fn engine_settings_outside_their_limits_are_rejected() {
        let limits = PreferenceLimits::current();
        let invalid_edits: [fn(&mut Preferences, PreferenceLimits); 8] = [
            |p, l| p.undo_window_seconds = l.undo_window.max + 1,
            |p, l| p.poll_interval_seconds = l.poll_interval.min - 1,
            |p, l| p.poll_interval_seconds = l.poll_interval.max + 1,
            |p, l| p.uncertain_recheck_seconds = l.uncertain_recheck_interval.min - 1,
            |p, _| p.draft_push_delay_seconds = 0,
            |p, l| p.draft_push_delay_seconds = l.draft_push_delay.max + 1,
            |p, _| p.poll_interval_seconds = 0,
            |p, _| p.version = 2,
        ];
        for edit in invalid_edits {
            let mut preferences = Preferences::default();
            edit(&mut preferences, limits);
            assert_eq!(preferences.validate(), Err(InvalidPreferences));
        }
    }

    #[test]
    fn the_undo_window_may_be_turned_off_and_never_exceeds_the_engine_cap() {
        let with_undo_window = |undo_window_seconds| Preferences {
            undo_window_seconds,
            ..Preferences::default()
        };
        let cap = whole_seconds(MAX_UNDO_WINDOW);
        assert_eq!(with_undo_window(0).validate(), Ok(()));
        assert_eq!(with_undo_window(cap).validate(), Ok(()));
        assert_eq!(
            with_undo_window(cap + 1).validate(),
            Err(InvalidPreferences)
        );
    }

    #[test]
    fn preferences_are_applied_to_the_engines_sync_settings() {
        let preferences = Preferences {
            poll_interval_seconds: 300,
            uncertain_recheck_seconds: 120,
            draft_push_delay_seconds: 20,
            ..Preferences::default()
        };
        let settings = preferences.sync_settings();
        assert_eq!(settings.poll_interval, Duration::from_secs(300));
        assert_eq!(
            settings.uncertain_recheck_interval,
            Duration::from_secs(120)
        );
        assert_eq!(settings.draft_push_delay, Duration::from_secs(20));
        // Settings the person cannot change keep the engine's values.
        assert_eq!(settings.page_size, SyncSettings::default().page_size);
    }

    #[test]
    fn older_preferences_keep_existing_choices_and_default_remote_content_on() {
        let mut old = serde_json::to_value(Preferences {
            compact: true,
            ..Preferences::default()
        })
        .expect("valid test preferences");
        old.as_object_mut()
            .expect("valid test preferences")
            .remove("remoteImages");
        old.as_object_mut()
            .expect("valid test preferences")
            .remove("remoteStyles");
        old.as_object_mut()
            .expect("valid test preferences")
            .remove("mailNotifications");
        old.as_object_mut()
            .expect("valid test preferences")
            .remove("sidebarLayout");
        old.as_object_mut()
            .expect("valid test preferences")
            .remove("collapsedAccounts");
        let restored: Preferences = serde_json::from_value(old).expect("valid test preferences");
        assert!(restored.compact && restored.remote_images && restored.remote_styles);
        assert!(!restored.mail_notifications);
        assert_eq!(restored.sidebar_layout, SidebarLayout::Accounts);
        assert!(restored.collapsed_accounts.is_empty());
        let disabled = Preferences {
            remote_images: false,
            remote_styles: false,
            ..restored
        };
        let round_trip = serde_json::from_str::<Preferences>(
            &serde_json::to_string(&disabled).expect("valid test preferences"),
        )
        .expect("valid test preferences");
        assert_eq!(round_trip, disabled);
    }

    #[test]
    fn unknown_fields_and_themes_are_rejected_when_reading() {
        let valid = serde_json::to_value(Preferences::default()).expect("serialize");
        let mut with_extra = valid.clone();
        with_extra["unexpected"] = true.into();
        assert!(serde_json::from_value::<Preferences>(with_extra).is_err());
        let mut with_theme = valid.clone();
        with_theme["theme"] = "sepia".into();
        assert!(serde_json::from_value::<Preferences>(with_theme).is_err());
        assert_eq!(valid["theme"], "system");
        assert_eq!(valid["undoWindowSeconds"], 10);
    }
}
