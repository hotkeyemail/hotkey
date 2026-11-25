//! The shortcut settings schema and its validation. Keyboard context and resolution
//! stay in the interface.
use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize};

use crate::{
    config::{ConfigSchema, InvalidValue},
    document::{Entry, Kind},
};

mod store;

pub use store::{ShortcutError, ShortcutStore};

/// Declares [`ShortcutCommandId`] from one list of variants and the names they have in
/// the settings file, so the enum, [`ShortcutCommandId::ALL`], the names and the keys the
/// schema reports as known cannot drift apart.
macro_rules! shortcut_commands {
    ($($(#[$attribute:meta])* $variant:ident = $name:literal,)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[cfg_attr(feature = "specta", derive(specta::Type))]
        pub enum ShortcutCommandId {
            $($(#[$attribute])* #[serde(rename = $name)] $variant,)+
        }

        impl ShortcutCommandId {
            /// Every command, in the order the default file lists them.
            pub const ALL: &'static [Self] = &[$(Self::$variant,)+];

            /// The command's name in the settings file.
            pub const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }

            fn from_name(name: &str) -> Option<Self> {
                match name {
                    $($name => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }

        /// The commands a preset's table may override.
        const COMMAND_ENTRIES: &[Entry] = &[$(Entry { key: $name, kind: Kind::Value },)+];
    };
}

shortcut_commands! {
    ExitSettings = "exitSettings",
    ListTop = "listTop",
    ToggleSidebar = "toggleSidebar",
    Commands = "commands",
    Compose = "compose",
    Settings = "settings",
    Shortcuts = "shortcuts",
    Inbox = "inbox",
    GoStarred = "goStarred",
    GoSent = "goSent",
    GoDrafts = "goDrafts",
    GoTrash = "goTrash",
    GoSpam = "goSpam",
    /// Moves to the next connected account, wrapping after the last.
    SwitchAccount = "switchAccount",
    /// Shows the mail of every account together.
    ShowAllAccounts = "showAllAccounts",
    /// Shows one account's mail: the first, second and so on in the person's order.
    ShowAccount1 = "showAccount1",
    ShowAccount2 = "showAccount2",
    ShowAccount3 = "showAccount3",
    ShowAccount4 = "showAccount4",
    ShowAccount5 = "showAccount5",
    ShowAccount6 = "showAccount6",
    ShowAccount7 = "showAccount7",
    ShowAccount8 = "showAccount8",
    ShowAccount9 = "showAccount9",
    /// Opens the folder picker for the open message.
    MoveToFolder = "moveToFolder",
    /// Focuses the search box.
    Search = "search",
    Next = "next",
    Previous = "previous",
    First = "first",
    Last = "last",
    /// Starts or ends selecting several conversations; while it is on, moving extends the range.
    ToggleSelect = "toggleSelect",
    /// Moves to the next conversation and extends the selection to it.
    ExtendNext = "extendNext",
    /// Moves to the previous conversation and extends the selection to it.
    ExtendPrevious = "extendPrevious",
    /// Selects every loaded conversation of the list.
    SelectAll = "selectAll",
    Reply = "reply",
    ReplyAll = "replyAll",
    Forward = "forward",
    Star = "star",
    Archive = "archive",
    Trash = "trash",
    /// Reports the selected message as spam, or, in Spam, marks it as not spam.
    Spam = "spam",
    ToggleRead = "toggleRead",
    MarkRead = "markRead",
    MarkUnread = "markUnread",
    Undo = "undo",
    SyncNow = "syncNow",
    /// Pauses background downloading, or resumes it.
    ToggleDownloads = "toggleDownloads",
    Send = "send",
    ToggleBold = "toggleBold",
    ToggleItalic = "toggleItalic",
    InsertLink = "insertLink",
    ToggleInlineCode = "toggleInlineCode",
    ToggleBulletedList = "toggleBulletedList",
    ToggleNumberedList = "toggleNumberedList",
    ToggleQuote = "toggleQuote",
    IndentListItem = "indentListItem",
    OutdentListItem = "outdentListItem",
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ShortcutPreset {
    Superhuman,
    Gmail,
    Outlook,
}

/// A preset's overrides. A command this version does not know is skipped, so a file
/// written for a newer version still loads; the schema reports it as ignored.
fn known_commands<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<ShortcutCommandId, Vec<String>>, D::Error> {
    struct CommandsVisitor;
    impl<'de> serde::de::Visitor<'de> for CommandsVisitor {
        type Value = BTreeMap<ShortcutCommandId, Vec<String>>;

        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a table of shortcut overrides")
        }

        fn visit_map<M: serde::de::MapAccess<'de>>(
            self,
            mut map: M,
        ) -> Result<Self::Value, M::Error> {
            let mut known = BTreeMap::new();
            while let Some(name) = map.next_key::<String>()? {
                if let Some(command) = ShortcutCommandId::from_name(&name) {
                    known.insert(command, map.next_value()?);
                } else {
                    let _ = map.next_value::<serde::de::IgnoredAny>()?;
                }
            }
            Ok(known)
        }
    }
    deserializer.deserialize_map(CommandsVisitor)
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default)]
pub struct ShortcutOverrides {
    // Skipping unknown commands changes how the map is read, not what the interface
    // sends, so the generated type is the plain map.
    #[serde(deserialize_with = "known_commands")]
    #[cfg_attr(feature = "specta", specta(type = BTreeMap<ShortcutCommandId, Vec<String>>))]
    pub superhuman: BTreeMap<ShortcutCommandId, Vec<String>>,
    #[serde(deserialize_with = "known_commands")]
    #[cfg_attr(feature = "specta", specta(type = BTreeMap<ShortcutCommandId, Vec<String>>))]
    pub gmail: BTreeMap<ShortcutCommandId, Vec<String>>,
    #[serde(deserialize_with = "known_commands")]
    #[cfg_attr(feature = "specta", specta(type = BTreeMap<ShortcutCommandId, Vec<String>>))]
    pub outlook: BTreeMap<ShortcutCommandId, Vec<String>>,
}

/// The shortcut settings, read from `shortcuts.toml`. A key missing from the file takes
/// its default, so a file with only a `preset` is enough.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(default, rename_all = "camelCase")]
pub struct ShortcutConfig {
    pub version: u8,
    pub preset: ShortcutPreset,
    pub single_keys: bool,
    pub overrides: ShortcutOverrides,
}

impl Default for ShortcutConfig {
    fn default() -> Self {
        Self {
            version: 1,
            preset: ShortcutPreset::Superhuman,
            single_keys: true,
            overrides: ShortcutOverrides::default(),
        }
    }
}

/// The most bindings one command may have.
const MAX_BINDINGS: usize = 8;

const KEYS: &[Entry] = &[
    Entry {
        key: "version",
        kind: Kind::Value,
    },
    Entry {
        key: "preset",
        kind: Kind::Value,
    },
    Entry {
        key: "singleKeys",
        kind: Kind::Value,
    },
    Entry {
        key: "overrides",
        kind: Kind::Table(&[
            Entry {
                key: "superhuman",
                kind: Kind::Table(COMMAND_ENTRIES),
            },
            Entry {
                key: "gmail",
                kind: Kind::Table(COMMAND_ENTRIES),
            },
            Entry {
                key: "outlook",
                kind: Kind::Table(COMMAND_ENTRIES),
            },
        ]),
    },
];

impl ConfigSchema for ShortcutConfig {
    const KEYS: &'static [Entry] = KEYS;
    const TEMPLATE: &'static str = include_str!("../../templates/shortcuts.toml");

    fn validate(&self) -> Result<(), InvalidValue> {
        ShortcutConfig::validate(self)
    }
}

impl ShortcutConfig {
    /// Validates persisted schema invariants independently of the browser.
    /// Conflicts remain editable: the interface's resolution disables ambiguous bindings.
    ///
    /// # Errors
    ///
    /// The key of the first value that is not accepted, such as `overrides.gmail.compose`.
    pub fn validate(&self) -> Result<(), InvalidValue> {
        if self.version != 1 {
            return Err(InvalidValue {
                key: "version".into(),
            });
        }
        for (preset, overrides) in [
            ("superhuman", &self.overrides.superhuman),
            ("gmail", &self.overrides.gmail),
            ("outlook", &self.overrides.outlook),
        ] {
            for (command, bindings) in overrides {
                if bindings.len() > MAX_BINDINGS
                    || bindings.iter().any(|binding| !valid_binding(binding))
                {
                    return Err(InvalidValue {
                        key: format!("overrides.{preset}.{}", command.name()),
                    });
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
    use crate::document;

    fn config() -> ShortcutConfig {
        ShortcutConfig::default()
    }

    fn invalid(key: &str) -> Result<(), InvalidValue> {
        Err(InvalidValue { key: key.into() })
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
    fn rejects_unsupported_versions_and_unbounded_or_malformed_bindings_by_key() {
        let mut preferences = config();
        preferences.version = 2;
        assert_eq!(preferences.validate(), invalid("version"));
        preferences.version = 1;
        for bad in [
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
                .insert(ShortcutCommandId::Compose, vec![bad.into()]);
            assert_eq!(
                preferences.validate(),
                invalid("overrides.superhuman.compose"),
                "{bad}"
            );
        }
        preferences.overrides.superhuman.clear();
        preferences
            .overrides
            .outlook
            .insert(ShortcutCommandId::ToggleBold, vec!["c".into(); 9]);
        assert_eq!(
            preferences.validate(),
            invalid("overrides.outlook.toggleBold")
        );
    }

    #[test]
    fn every_command_has_its_camel_case_name_in_the_file() {
        for command in ShortcutCommandId::ALL {
            let serialized = serde_json::to_value(command).expect("serialize");
            assert_eq!(serialized, command.name());
            assert_eq!(ShortcutCommandId::from_name(command.name()), Some(*command));
        }
        let mut names: Vec<_> = ShortcutCommandId::ALL.iter().map(|c| c.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(
            names.len(),
            ShortcutCommandId::ALL.len(),
            "names are unique"
        );
        for (name, expected) in [
            ("toggleBold", ShortcutCommandId::ToggleBold),
            ("insertLink", ShortcutCommandId::InsertLink),
            ("toggleInlineCode", ShortcutCommandId::ToggleInlineCode),
            ("toggleBulletedList", ShortcutCommandId::ToggleBulletedList),
            ("toggleNumberedList", ShortcutCommandId::ToggleNumberedList),
            ("toggleQuote", ShortcutCommandId::ToggleQuote),
            ("indentListItem", ShortcutCommandId::IndentListItem),
            ("outdentListItem", ShortcutCommandId::OutdentListItem),
        ] {
            assert_eq!(expected.name(), name);
        }
    }

    #[test]
    fn explicit_empty_overrides_leave_a_command_unbound_and_survive_a_roundtrip() {
        let mut preferences = config();
        for command in [
            ShortcutCommandId::ToggleBold,
            ShortcutCommandId::ToggleItalic,
        ] {
            preferences.overrides.superhuman.insert(command, Vec::new());
        }
        let json = serde_json::to_string(&preferences).expect("serialize preferences");
        assert!(json.contains("\"toggleBold\":[]"));
        let restored: ShortcutConfig = serde_json::from_str(&json).expect("read preferences");
        assert_eq!(restored, preferences);
    }

    #[test]
    fn an_unknown_preset_value_is_refused_but_unknown_commands_and_keys_are_skipped() {
        assert!(serde_json::from_str::<ShortcutConfig>(r#"{"preset":"unknown"}"#).is_err());
        let restored: ShortcutConfig = serde_json::from_str(
            r#"{"preset":"gmail","newOption":1,"overrides":{"gmail":{"unknown":["x"],"compose":["c"]},"vim":{}}}"#,
        )
        .expect("a newer file still loads");
        assert_eq!(restored.preset, ShortcutPreset::Gmail);
        assert_eq!(
            restored.overrides.gmail,
            BTreeMap::from([(ShortcutCommandId::Compose, vec!["c".to_owned()])])
        );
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

    #[test]
    fn the_schema_names_every_key_of_the_struct() {
        let serialized = serde_json::to_value(ShortcutConfig::default()).expect("serialize");
        let mut fields: Vec<&str> = serialized
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        fields.sort_unstable();
        let mut named: Vec<&str> = KEYS.iter().map(|entry| entry.key).collect();
        named.sort_unstable();
        assert_eq!(fields, named);
        let overrides = serialized["overrides"].as_object().expect("object");
        let mut presets: Vec<&str> = overrides.keys().map(String::as_str).collect();
        presets.sort_unstable();
        assert_eq!(presets, vec!["gmail", "outlook", "superhuman"]);
    }

    #[test]
    fn the_default_file_shows_every_setting_and_command_and_parses_to_the_defaults() {
        let template = ShortcutConfig::TEMPLATE;
        let read: ShortcutConfig = document::deserialize(template).expect("the template is valid");
        assert_eq!(read, ShortcutConfig::default());
        let parsed = document::parse(template).expect("the template is TOML");
        assert!(document::unknown_keys(&parsed, KEYS).is_empty());
        for key in ["version", "preset", "singleKeys"] {
            assert!(
                template
                    .lines()
                    .any(|line| line.starts_with(&format!("{key} ="))),
                "{key} is shown"
            );
        }
        for preset in ["superhuman", "gmail", "outlook"] {
            assert!(
                template.contains(&format!("[overrides.{preset}]")),
                "{preset}"
            );
        }
        for command in ShortcutCommandId::ALL {
            let listed = template.lines().any(|line| {
                line.strip_prefix("#").is_some_and(|rest| {
                    rest.split_whitespace().any(|word| {
                        word.trim_matches(|c: char| !c.is_alphanumeric()) == command.name()
                    })
                })
            });
            assert!(listed, "{} is listed", command.name());
        }
    }
}
