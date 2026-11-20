//! The shortcut settings schema and its validation. Keyboard context and resolution
//! stay in the interface.
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

mod store;

pub use store::{ShortcutError, load, save};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ShortcutCommandId {
    ExitSettings,
    ListTop,
    ToggleSidebar,
    Commands,
    Compose,
    Settings,
    Shortcuts,
    Inbox,
    GoStarred,
    GoSent,
    GoDrafts,
    GoTrash,
    GoSpam,
    /// Moves to the next connected account, wrapping after the last.
    SwitchAccount,
    /// Opens the label picker for the open message.
    OpenLabels,
    /// Focuses the search box. Settings saved while this was the page filter name
    /// it `filter`; see [`ShortcutConfig::from_stored_json`].
    Search,
    Next,
    Previous,
    First,
    Last,
    Reply,
    ReplyAll,
    Forward,
    Star,
    Archive,
    Trash,
    /// Reports the selected message as spam, or, in Spam, marks it as not spam.
    Spam,
    ToggleRead,
    MarkRead,
    MarkUnread,
    Undo,
    SyncNow,
    /// Pauses background downloading, or resumes it.
    ToggleDownloads,
    Send,
    ToggleBold,
    ToggleItalic,
    InsertLink,
    ToggleInlineCode,
    ToggleBulletedList,
    ToggleNumberedList,
    ToggleQuote,
    IndentListItem,
    OutdentListItem,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ShortcutPreset {
    Superhuman,
    Gmail,
    Outlook,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(deny_unknown_fields)]
pub struct ShortcutOverrides {
    pub superhuman: BTreeMap<ShortcutCommandId, Vec<String>>,
    pub gmail: BTreeMap<ShortcutCommandId, Vec<String>>,
    pub outlook: BTreeMap<ShortcutCommandId, Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutConfig {
    pub version: u8,
    pub preset: ShortcutPreset,
    pub single_keys: bool,
    pub overrides: ShortcutOverrides,
}

/// The command that focused the page filter before search existed. Saved settings
/// still use this name for it.
const RETIRED_FILTER_COMMAND: &str = "filter";

impl ShortcutConfig {
    /// Reads saved settings, moving bindings saved under the retired `filter`
    /// command to `search` so a person's choice for the `/` key survives.
    pub fn from_stored_json(json: &str) -> Result<Self, ShortcutError> {
        let mut stored: serde_json::Value =
            serde_json::from_str(json).map_err(|_| ShortcutError::InvalidConfig)?;
        let presets = stored
            .get_mut("overrides")
            .and_then(serde_json::Value::as_object_mut);
        for overrides in presets.into_iter().flat_map(|presets| presets.values_mut()) {
            let Some(commands) = overrides.as_object_mut() else {
                continue;
            };
            if let Some(bindings) = commands.remove(RETIRED_FILTER_COMMAND) {
                // An explicit `search` entry wins over the retired name.
                commands.entry("search").or_insert(bindings);
            }
        }
        serde_json::from_value(stored).map_err(|_| ShortcutError::InvalidConfig)
    }

    /// Validate persisted schema invariants independently of the browser.
    /// Conflicts remain editable: UI resolution disables ambiguous bindings.
    pub fn validate(&self) -> Result<(), ShortcutError> {
        if self.version != 1 {
            return Err(ShortcutError::InvalidConfig);
        }
        for overrides in [
            &self.overrides.superhuman,
            &self.overrides.gmail,
            &self.overrides.outlook,
        ] {
            for bindings in overrides.values() {
                if bindings.len() > 8 || bindings.iter().any(|binding| !valid_binding(binding)) {
                    return Err(ShortcutError::InvalidConfig);
                }
            }
        }
        Ok(())
    }
}

fn valid_binding(binding: &str) -> bool {
    // JavaScript's limit counts UTF-16 code units, so persisted limits agree.
    if binding.encode_utf16().count() > 100 {
        return false;
    }
    let strokes: Vec<_> = binding.split(' ').collect();
    (1..=4).contains(&strokes.len()) && strokes.into_iter().all(valid_stroke)
}

fn valid_stroke(stroke: &str) -> bool {
    let mut parts: Vec<_> = stroke.split('+').collect();
    let Some(key) = parts.pop() else {
        return false;
    };
    let named_key = matches!(
        key,
        "ArrowDown"
            | "ArrowUp"
            | "ArrowLeft"
            | "ArrowRight"
            | "Home"
            | "End"
            | "PageUp"
            | "PageDown"
            | "Enter"
            | "Delete"
            | "Backspace"
            | "Tab"
            | "Escape"
            | "Space"
    );
    let function_key = key.strip_prefix('F').is_some_and(|number| {
        number
            .parse::<u8>()
            .is_ok_and(|number| (1..=12).contains(&number))
            && !number.starts_with('0')
    });
    let character_key = key.chars().count() == 1
        && !key.chars().any(char::is_whitespace)
        && key != "+"
        && key.to_lowercase() == key;
    if !named_key && !function_key && !character_key {
        return false;
    }
    if parts.contains(&"Mod") && parts.contains(&"Ctrl") {
        return false;
    }
    let modifiers = ["Mod", "Ctrl", "Alt", "Shift"];
    let mut previous = None;
    for modifier in parts {
        let Some(index) = modifiers
            .iter()
            .position(|candidate| *candidate == modifier)
        else {
            return false;
        };
        if previous.is_some_and(|previous| previous >= index) {
            return false;
        }
        previous = Some(index);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> ShortcutConfig {
        ShortcutConfig {
            version: 1,
            preset: ShortcutPreset::Superhuman,
            single_keys: true,
            overrides: ShortcutOverrides {
                superhuman: BTreeMap::new(),
                gmail: BTreeMap::new(),
                outlook: BTreeMap::new(),
            },
        }
    }

    #[test]
    fn preserves_version_one_schema_and_explicit_removals() {
        let mut original = config();
        original
            .overrides
            .gmail
            .insert(ShortcutCommandId::Compose, Vec::new());
        original
            .overrides
            .outlook
            .insert(ShortcutCommandId::ReplyAll, vec!["Mod+Shift+r".into()]);
        let json = serde_json::to_string(&original).expect("serialize preferences");
        assert!(json.contains("\"singleKeys\":true"));
        assert!(json.contains("\"replyAll\""));
        let restored: ShortcutConfig = serde_json::from_str(&json).expect("read preferences");
        assert_eq!(restored, original);
        assert_eq!(restored.validate(), Ok(()));
    }

    #[test]
    fn rejects_unsupported_versions_and_unbounded_or_malformed_bindings() {
        let mut preferences = config();
        preferences.version = 2;
        assert_eq!(preferences.validate(), Err(ShortcutError::InvalidConfig));
        preferences.version = 1;
        for invalid in [
            "",
            "Mod+Ctrl+k",
            "Shift+Mod+k",
            "Mod+Mod+k",
            "F01",
            "g  i",
            "g g g g g",
            "A",
        ] {
            preferences
                .overrides
                .superhuman
                .insert(ShortcutCommandId::Compose, vec![invalid.into()]);
            assert_eq!(
                preferences.validate(),
                Err(ShortcutError::InvalidConfig),
                "{invalid}"
            );
        }
        preferences
            .overrides
            .superhuman
            .insert(ShortcutCommandId::Compose, vec!["c".into(); 9]);
        assert_eq!(preferences.validate(), Err(ShortcutError::InvalidConfig));
    }

    #[test]
    fn stores_composer_formatting_commands_by_their_camel_case_ids() {
        let formatting_commands = [
            (ShortcutCommandId::ToggleBold, "toggleBold"),
            (ShortcutCommandId::ToggleItalic, "toggleItalic"),
            (ShortcutCommandId::InsertLink, "insertLink"),
            (ShortcutCommandId::ToggleInlineCode, "toggleInlineCode"),
            (ShortcutCommandId::ToggleBulletedList, "toggleBulletedList"),
            (ShortcutCommandId::ToggleNumberedList, "toggleNumberedList"),
            (ShortcutCommandId::ToggleQuote, "toggleQuote"),
            (ShortcutCommandId::IndentListItem, "indentListItem"),
            (ShortcutCommandId::OutdentListItem, "outdentListItem"),
        ];
        let mut preferences = config();
        for (command, _) in formatting_commands {
            // An explicit empty override is how a command is left unbound.
            preferences.overrides.superhuman.insert(command, Vec::new());
        }
        let json = serde_json::to_string(&preferences).expect("serialize preferences");
        for (_, id) in formatting_commands {
            assert!(json.contains(&format!("\"{id}\":[]")), "{id}");
        }
        let restored: ShortcutConfig = serde_json::from_str(&json).expect("read preferences");
        assert_eq!(restored, preferences);
        assert_eq!(restored.validate(), Ok(()));
    }

    #[test]
    fn rejects_unknown_commands_and_presets_at_deserialization() {
        for json in [
            r#"{"version":1,"preset":"unknown","singleKeys":true,"overrides":{"superhuman":{},"gmail":{},"outlook":{}}}"#,
            r#"{"version":1,"preset":"gmail","singleKeys":true,"overrides":{"superhuman":{"unknown":["x"]},"gmail":{},"outlook":{}}}"#,
        ] {
            assert!(serde_json::from_str::<ShortcutConfig>(json).is_err());
        }
    }

    #[test]
    fn settings_saved_for_the_old_page_filter_apply_to_search()
    -> Result<(), Box<dyn std::error::Error>> {
        let saved = r#"{"version":1,"preset":"gmail","singleKeys":true,"overrides":{"superhuman":{},"gmail":{"filter":["f"]},"outlook":{}}}"#;

        let config = ShortcutConfig::from_stored_json(saved).map_err(|_| "saved settings")?;

        assert_eq!(
            config.overrides.gmail.get(&ShortcutCommandId::Search),
            Some(&vec!["f".to_owned()])
        );
        assert!(serde_json::to_string(&config)?.contains(r#""search":["f"]"#));
        Ok(())
    }

    #[test]
    fn a_saved_search_binding_wins_over_the_retired_filter_name()
    -> Result<(), Box<dyn std::error::Error>> {
        let saved = r#"{"version":1,"preset":"gmail","singleKeys":true,"overrides":{"superhuman":{},"gmail":{"filter":["f"],"search":["x"]},"outlook":{}}}"#;

        let config = ShortcutConfig::from_stored_json(saved).map_err(|_| "saved settings")?;

        assert_eq!(
            config.overrides.gmail.get(&ShortcutCommandId::Search),
            Some(&vec!["x".to_owned()])
        );
        Ok(())
    }

    #[test]
    fn accepts_valid_sequences_and_unicode_keys_without_resolving_conflicts() {
        for binding in ["g g", "Mod+Shift+r", "Ctrl+]", "ArrowDown", "F12", "é", "?"] {
            assert!(valid_binding(binding), "{binding}");
        }
        let mut preferences = config();
        preferences
            .overrides
            .superhuman
            .insert(ShortcutCommandId::Compose, vec!["c".into()]);
        preferences
            .overrides
            .superhuman
            .insert(ShortcutCommandId::Reply, vec!["c".into()]);
        assert_eq!(preferences.validate(), Ok(()));
    }
}
