//! TOML parsing and comment-preserving edits.
//!
//! A person owns their file: its comments, key order and spacing. [`merge`] copies
//! changed values from a freshly serialized document into the person's document and
//! leaves everything else as written, including keys it does not know.
use serde::{Serialize, de::DeserializeOwned};
use toml_edit::{DocumentMut, Item, TableLike, Value};

/// A document that cannot be used, with the line to look at when there is one. Parser
/// messages are not carried: they quote the file's contents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidDocument {
    pub line: Option<usize>,
}

impl std::fmt::Display for InvalidDocument {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.line {
            Some(line) => write!(formatter, "invalid TOML near line {line}"),
            None => formatter.write_str("invalid TOML"),
        }
    }
}

impl std::error::Error for InvalidDocument {}

/// The 1-based line holding byte `offset` of `text`.
fn line_at(text: &str, offset: usize) -> usize {
    let end = offset.min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|byte| **byte == b'\n')
        .count()
        + 1
}

/// Parses `text` for editing.
///
/// # Errors
///
/// [`InvalidDocument`] naming the line of the first syntax error.
pub fn parse(text: &str) -> Result<DocumentMut, InvalidDocument> {
    text.parse::<DocumentMut>()
        .map_err(|error| InvalidDocument {
            line: error.span().map(|span| line_at(text, span.start)),
        })
}

/// Reads `text` into `T`. Keys `T` does not name are ignored; see [`unknown_keys`].
///
/// # Errors
///
/// [`InvalidDocument`] naming the line of the syntax error or of the value `T` refused.
pub fn deserialize<T: DeserializeOwned>(text: &str) -> Result<T, InvalidDocument> {
    toml_edit::de::from_str(text).map_err(|error| InvalidDocument {
        line: error.span().map(|span| line_at(text, span.start)),
    })
}

/// Serializes `value` as a TOML document. A `None` is left out, since TOML has no null.
///
/// # Errors
///
/// [`InvalidDocument`] without a line when `value` has no TOML form.
pub fn to_document<T: Serialize>(value: &T) -> Result<DocumentMut, InvalidDocument> {
    let mut json = serde_json::to_value(value).map_err(|_| InvalidDocument { line: None })?;
    strip_nulls(&mut json);
    toml_edit::ser::to_document(&json).map_err(|_| InvalidDocument { line: None })
}

fn strip_nulls(value: &mut serde_json::Value) {
    if let serde_json::Value::Object(map) = value {
        map.retain(|_, entry| !entry.is_null());
        map.values_mut().for_each(strip_nulls);
    }
}

/// What a table may contain, for [`unknown_keys`] and [`merge`].
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    /// A single value: a string, number, boolean or array.
    Value,
    /// A table with a fixed set of keys.
    Table(&'static [Entry]),
    /// A table whose keys are the person's to choose, such as per-command overrides. Its
    /// contents are checked by the type that reads them, not by the key walk.
    Open,
}

#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub key: &'static str,
    pub kind: Kind,
}

/// The keys of `document` that `schema` does not name, as dotted paths like
/// `shortcuts.preset`, in file order. A person may add them by hand or a newer version
/// of the app may have; they are kept when the file is saved.
pub fn unknown_keys(document: &DocumentMut, schema: &[Entry]) -> Vec<String> {
    let mut found = Vec::new();
    collect_unknown(document.as_table(), schema, "", &mut found);
    found
}

fn collect_unknown(table: &dyn TableLike, schema: &[Entry], prefix: &str, found: &mut Vec<String>) {
    for (key, item) in table.iter() {
        let path = if prefix.is_empty() {
            key.to_owned()
        } else {
            format!("{prefix}.{key}")
        };
        match schema.iter().find(|entry| entry.key == key) {
            None => found.push(path),
            Some(Entry {
                kind: Kind::Table(children),
                ..
            }) => {
                if let Some(child) = item.as_table_like() {
                    collect_unknown(child, children, &path, found);
                }
            }
            Some(_) => {}
        }
    }
}

/// Makes `document` hold the values in `updated` for every key `schema` names, and
/// nothing else changes. A key `updated` no longer has is removed. A value that did
/// not change keeps its exact text, and a value that did keeps its spacing and
/// trailing comment. A key the file lacks is added only when its value differs from the
/// one in `defaults`, so a short file stays short and follows the defaults of the day.
pub fn merge(
    document: &mut DocumentMut,
    updated: &DocumentMut,
    defaults: &DocumentMut,
    schema: &[Entry],
) {
    merge_table(
        document.as_table_mut(),
        updated.as_table(),
        Some(defaults.as_table()),
        Some(schema),
    );
}

/// `schema` is `None` inside an open table, where every key of either side is managed.
fn merge_table(
    current: &mut dyn TableLike,
    updated: &dyn TableLike,
    defaults: Option<&dyn TableLike>,
    schema: Option<&[Entry]>,
) {
    let keys: Vec<(String, Option<Kind>)> = match schema {
        Some(entries) => entries
            .iter()
            .map(|entry| (entry.key.to_owned(), Some(entry.kind)))
            .collect(),
        None => {
            let mut keys: Vec<String> = current.iter().map(|(key, _)| key.to_owned()).collect();
            for (key, _) in updated.iter() {
                if !keys.iter().any(|known| known == key) {
                    keys.push(key.to_owned());
                }
            }
            keys.into_iter().map(|key| (key, None)).collect()
        }
    };
    for (key, kind) in keys {
        let Some(new) = updated.get(&key) else {
            current.remove(&key);
            continue;
        };
        let default = defaults.and_then(|table| table.get(&key));
        let Some(old) = current.get_mut(&key) else {
            if default.is_some_and(|default| same_item(new, default)) {
                continue;
            }
            let separate = !current.is_empty();
            current.insert(&key, added(new, separate));
            continue;
        };
        let default_table = default.and_then(Item::as_table_like);
        match (old.as_table_like_mut(), new.as_table_like(), kind) {
            (Some(old_table), Some(new_table), Some(Kind::Table(children))) => {
                merge_table(old_table, new_table, default_table, Some(children));
            }
            (Some(old_table), Some(new_table), Some(Kind::Open) | None) => {
                merge_table(old_table, new_table, default_table, None);
            }
            _ => replace(old, new),
        }
    }
}

/// Whether two items mean the same, tables key by key.
fn same_item(first: &Item, second: &Item) -> bool {
    match (first, second) {
        (Item::Value(a), Item::Value(b)) => same_value(a, b),
        _ => match (first.as_table_like(), second.as_table_like()) {
            (Some(a), Some(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .all(|(key, x)| b.get(key).is_some_and(|y| same_item(x, y)))
            }
            _ => false,
        },
    }
}

/// A copy of `item` for a key the person's file lacks. A table header that follows
/// other content gets a blank line before it.
fn added(item: &Item, after_content: bool) -> Item {
    let mut item = item.clone();
    if after_content && let Item::Table(table) = &mut item {
        table.decor_mut().set_prefix("\n");
    }
    item
}

/// Replaces `old` with `new` unless they already mean the same, carrying over the
/// spacing and trailing comment of a replaced value.
fn replace(old: &mut Item, new: &Item) {
    match (&mut *old, new) {
        (Item::Value(old_value), Item::Value(new_value)) => {
            if !same_value(old_value, new_value) {
                let decor = old_value.decor().clone();
                let mut replacement = match (&*old_value, new_value) {
                    (Value::Array(old), Value::Array(new)) => Value::Array(merge_array(old, new)),
                    _ => new_value.clone(),
                };
                *replacement.decor_mut() = decor;
                *old_value = replacement;
            }
        }
        _ => *old = new.clone(),
    }
}

/// Reuses formatted bindings, including interior comments, in the submitted order.
fn merge_array(old: &toml_edit::Array, new: &toml_edit::Array) -> toml_edit::Array {
    let mut merged = old.clone();
    merged.clear();
    let mut used = vec![false; old.len()];
    let mut last_old_position = None;
    for value in new.iter() {
        let retained = old
            .iter()
            .enumerate()
            .find(|(index, old_value)| !used[*index] && same_value(old_value, value));
        let mut formatted = if let Some((index, value)) = retained {
            used[index] = true;
            value.clone()
        } else {
            value.clone()
        };
        // The old array's trailing text can hold the last binding's inline comment.
        // Move it before the next binding so that comment stays with its binding.
        if last_old_position == old.len().checked_sub(1) && last_old_position.is_some() {
            let trailing = old.trailing().as_str().unwrap_or("");
            if trailing.contains('#') {
                let prefix = formatted
                    .decor()
                    .prefix()
                    .and_then(|prefix| prefix.as_str())
                    .unwrap_or("");
                let combined = format!("{trailing}{prefix}");
                formatted.decor_mut().set_prefix(combined);
                merged.set_trailing(if trailing.contains('\n') { "\n" } else { "" });
            }
        }
        last_old_position = retained.map(|(index, _)| index);
        merged.push_formatted(formatted);
    }
    merged
}

/// Whether two values mean the same, however each was written (`1_0` and `10`).
fn same_value(first: &Value, second: &Value) -> bool {
    match (first, second) {
        (Value::String(a), Value::String(b)) => a.value() == b.value(),
        (Value::Integer(a), Value::Integer(b)) => a.value() == b.value(),
        (Value::Float(a), Value::Float(b)) => a.value() == b.value(),
        (Value::Boolean(a), Value::Boolean(b)) => a.value() == b.value(),
        (Value::Datetime(a), Value::Datetime(b)) => a.value() == b.value(),
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b.iter()).all(|(x, y)| same_value(x, y))
        }
        (Value::InlineTable(a), Value::InlineTable(b)) => {
            a.len() == b.len()
                && a.iter().all(|(key, x)| {
                    b.get(key).is_some_and(|y| {
                        item_value(x)
                            .zip(item_value(y))
                            .is_some_and(|(x, y)| same_value(x, y))
                    })
                })
        }
        _ => false,
    }
}

fn item_value(value: &Value) -> Option<&Value> {
    Some(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMA: &[Entry] = &[
        Entry {
            key: "theme",
            kind: Kind::Value,
        },
        Entry {
            key: "compact",
            kind: Kind::Value,
        },
        Entry {
            key: "undo",
            kind: Kind::Value,
        },
        Entry {
            key: "sidebar",
            kind: Kind::Table(&[Entry {
                key: "layout",
                kind: Kind::Value,
            }]),
        },
        Entry {
            key: "overrides",
            kind: Kind::Open,
        },
    ];

    fn doc(text: &str) -> DocumentMut {
        parse(text).expect("valid fixture")
    }

    #[test]
    fn reordering_bindings_keeps_both_the_moved_and_existing_prefix_comments() {
        let mut document = doc(
            "[overrides.default]\ncompose = [\n    # comment for a\n    \"a\",\n    \"b\", # comment after b\n]\n",
        );
        merge(
            &mut document,
            &doc("[overrides.default]\ncompose = [\"b\", \"a\"]\n"),
            &doc(""),
            SCHEMA,
        );
        let text = document.to_string();
        assert!(text.contains("# comment for a"), "{text}");
        assert!(text.contains("# comment after b"), "{text}");
        #[derive(serde::Deserialize)]
        struct Settings {
            overrides:
                std::collections::BTreeMap<String, std::collections::BTreeMap<String, Vec<String>>>,
        }
        let saved: Settings = deserialize(&text).expect("valid edited file");
        assert_eq!(saved.overrides["default"]["compose"], vec!["b", "a"]);
    }

    #[test]
    fn appending_a_binding_keeps_comments_inside_the_array() {
        let mut document = doc(
            "[overrides.default]\ncompose = [\n    # primary binding\n    \"c\", # keep this comment\n]\n",
        );
        merge(
            &mut document,
            &doc("[overrides.default]\ncompose = [\"c\", \"Mod+k\"]\n"),
            &doc(""),
            SCHEMA,
        );
        let text = document.to_string();
        assert!(
            text.contains("# primary binding\n    \"c\", # keep this comment"),
            "{text}"
        );
        assert!(text.contains("\"Mod+k\""));
        assert!(parse(&text).is_ok());
    }

    #[test]
    fn a_value_is_written_as_a_document_without_its_nulls() {
        #[derive(serde::Serialize)]
        struct Settings {
            theme: &'static str,
            account: Option<u32>,
            folded: Vec<u32>,
        }
        let document = to_document(&Settings {
            theme: "dark",
            account: None,
            folded: vec![2, 5],
        })
        .expect("serializable");
        assert_eq!(document.to_string(), "folded = [2, 5]\ntheme = \"dark\"\n");
    }

    #[test]
    fn a_syntax_error_names_its_line_and_nothing_else() {
        let error = parse("theme = \"dark\"\ncompact = = true\n").expect_err("invalid");
        assert_eq!(error.line, Some(2));
        let rendered = error.to_string();
        assert!(rendered.contains("line 2") && !rendered.contains("compact"));
    }

    #[test]
    fn a_refused_value_names_its_line() {
        #[derive(serde::Deserialize)]
        struct Settings {
            #[allow(dead_code)]
            compact: bool,
        }
        let error = deserialize::<Settings>("\n\ncompact = \"yes\"\n")
            .err()
            .expect("a string is not a boolean");
        assert_eq!(error.line, Some(3));
    }

    #[test]
    fn unknown_keys_are_listed_with_their_dotted_path() {
        let document = doc(
            "theme = \"dark\"\nthme = 1\n[sidebar]\nlayout = \"a\"\nwidth = 3\n[overrides.default]\nanything = 1\n[extra]\nx = 1\n",
        );
        assert_eq!(
            unknown_keys(&document, SCHEMA),
            vec!["thme", "sidebar.width", "extra"]
        );
    }

    #[test]
    fn a_changed_value_keeps_its_comment_and_spacing() {
        let mut document =
            doc("# how it looks\ntheme   =   \"light\"   # my favourite\ncompact = false\n");
        let updated = doc("theme = \"dark\"\ncompact = false\n");
        merge(&mut document, &updated, &doc(""), SCHEMA);
        assert_eq!(
            document.to_string(),
            "# how it looks\ntheme   =   \"dark\"   # my favourite\ncompact = false\n"
        );
    }

    #[test]
    fn an_unchanged_value_keeps_the_way_it_was_written() {
        let mut document = doc("undo = 1_0  # ten\ncompact = false\n");
        let updated = doc("undo = 10\ncompact = true\n");
        merge(&mut document, &updated, &doc(""), SCHEMA);
        assert_eq!(document.to_string(), "undo = 1_0  # ten\ncompact = true\n");
    }

    #[test]
    fn unknown_keys_comments_and_tables_survive() {
        let text = "# mine\nnote = \"keep\"\n\n[extra]\nx = 1 # keep too\n";
        let mut document = doc(text);
        let updated = doc("theme = \"dark\"\n");
        merge(&mut document, &updated, &doc(""), SCHEMA);
        let merged = document.to_string();
        assert!(merged.contains("# mine\nnote = \"keep\""));
        assert!(merged.contains("[extra]\nx = 1 # keep too"));
        assert!(merged.contains("theme = \"dark\""));
    }

    #[test]
    fn a_key_the_update_no_longer_has_is_removed_and_a_new_one_is_added() {
        let mut document = doc("theme = \"dark\"\ncompact = true\n");
        let updated = doc("theme = \"dark\"\nundo = 5\n");
        merge(&mut document, &updated, &doc(""), SCHEMA);
        assert_eq!(document.to_string(), "theme = \"dark\"\nundo = 5\n");
    }

    #[test]
    fn nested_tables_merge_and_missing_tables_are_created() {
        let mut document = doc("[sidebar]\n# which view\nlayout = \"accounts\" # default\n");
        merge(
            &mut document,
            &doc("[sidebar]\nlayout = \"grouped\"\n"),
            &doc(""),
            SCHEMA,
        );
        assert_eq!(
            document.to_string(),
            "[sidebar]\n# which view\nlayout = \"grouped\" # default\n"
        );

        let mut empty = doc("theme = \"dark\"\n");
        let updated = doc("theme = \"dark\"\n[sidebar]\nlayout = \"grouped\"\n");
        merge(&mut empty, &updated, &doc(""), SCHEMA);
        assert_eq!(
            empty.to_string(),
            "theme = \"dark\"\n\n[sidebar]\nlayout = \"grouped\"\n"
        );
    }

    #[test]
    fn an_open_table_follows_the_update_key_by_key() {
        let mut document = doc(
            "[overrides.default]\n# mine\narchive = [\"e\"]\ntrash = [\"#\"]\n\n[overrides.vim]\nreply = [\"r\"]\n",
        );
        let updated = doc("[overrides.default]\narchive = [\"y\"]\n");
        merge(&mut document, &updated, &doc(""), SCHEMA);
        let merged = document.to_string();
        assert!(merged.contains("# mine\narchive = [\"y\"]"));
        assert!(!merged.contains("trash"), "a removed override is removed");
        assert!(!merged.contains("vim"), "a removed preset is removed");
    }

    #[test]
    fn inline_tables_and_dotted_keys_merge_like_tables() {
        let mut document = doc("sidebar = { layout = \"accounts\" }\n");
        merge(
            &mut document,
            &doc("[sidebar]\nlayout = \"grouped\"\n"),
            &doc(""),
            SCHEMA,
        );
        assert_eq!(document.to_string(), "sidebar = { layout = \"grouped\" }\n");

        let mut dotted = doc("sidebar.layout = \"accounts\"\ntheme = \"dark\"\n");
        merge(
            &mut dotted,
            &doc("theme = \"dark\"\n[sidebar]\nlayout = \"grouped\"\n"),
            &doc(""),
            SCHEMA,
        );
        assert_eq!(
            dotted.to_string(),
            "sidebar.layout = \"grouped\"\ntheme = \"dark\"\n"
        );
    }
}
