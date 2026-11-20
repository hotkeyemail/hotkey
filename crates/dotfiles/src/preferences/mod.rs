//! The settings a person can change: the interface choices and the engine settings,
//! with the limits this crate enforces. A front end reads and writes them through the
//! [`PreferencesStore`]; it never decides what is acceptable.
use std::time::Duration;

use serde::{Deserialize, Serialize};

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

/// How the sidebar lists mail: one section per account, or every account's folders merged.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum SidebarLayout {
    #[default]
    Accounts,
    Grouped,
}

/// The most collapsed accounts remembered; a person has far fewer, and the cap keeps
/// the file bounded.
pub const MAX_COLLAPSED_ACCOUNTS: usize = 64;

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
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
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
    /// Accounts whose sidebar section is folded, sorted. Only folding or unfolding a
    /// section changes it; saving the settings never does.
    #[serde(default)]
    pub collapsed_accounts: Vec<u32>,
    pub undo_window_seconds: u32,
    pub poll_interval_seconds: u32,
    pub uncertain_recheck_seconds: u32,
    pub draft_push_delay_seconds: u32,
    /// The account the person last had open, so the next launch starts there. Only
    /// opening an account changes it; saving the settings never does.
    #[serde(default)]
    pub last_viewed_account_id: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidPreferences;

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
            mail_notifications: false,
            sidebar_layout: SidebarLayout::default(),
            collapsed_accounts: Vec::new(),
            undo_window_seconds: DEFAULT_UNDO_WINDOW_SECONDS,
            poll_interval_seconds: DEFAULT_POLL_INTERVAL_SECONDS,
            uncertain_recheck_seconds: DEFAULT_UNCERTAIN_RECHECK_SECONDS,
            draft_push_delay_seconds: DEFAULT_DRAFT_PUSH_DELAY_SECONDS,
            last_viewed_account_id: None,
        }
    }
}

fn enabled_by_default() -> bool {
    true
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
        let remembered = self.collapsed_accounts.len() <= MAX_COLLAPSED_ACCOUNTS;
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

    #[test]
    fn defaults_are_valid() {
        assert_eq!(Preferences::default().validate(), Ok(()));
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
            Err(InvalidPreferences)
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
    fn older_preferences_keep_existing_choices_and_default_remote_content_on() {
        let mut old = serde_json::to_value(Preferences {
            compact: true,
            ..Preferences::default()
        })
        .expect("valid test preferences");
        for key in [
            "remoteImages",
            "remoteStyles",
            "mailNotifications",
            "sidebarLayout",
            "collapsedAccounts",
        ] {
            old.as_object_mut()
                .expect("valid test preferences")
                .remove(key);
        }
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
