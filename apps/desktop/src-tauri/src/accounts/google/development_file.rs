//! Development-only settings from the repository's `.env` file.
//!
//! Real environment variables always win; this only fills in what they leave unset,
//! so `bun run dev` works without exporting the Google client every session. The file
//! is not read in release builds, which take their configuration from the environment
//! alone. Values are never logged.

#[cfg(debug_assertions)]
pub(super) use self::reader::lookup;

/// Release builds never read the file.
#[cfg(not(debug_assertions))]
pub(super) fn lookup(_name: &str) -> Option<String> {
    None
}

#[cfg(debug_assertions)]
mod reader {
    use std::path::Path;

    /// The workspace root, three levels above the desktop crate. A compile-time path is
    /// acceptable because only debug builds, run from a checkout, ever read it.
    const DEVELOPMENT_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.env");

    /// The value of `name` in the development file, if the file exists and sets it.
    pub(in crate::accounts::google) fn lookup(name: &str) -> Option<String> {
        lookup_in(Path::new(DEVELOPMENT_FILE), name)
    }

    fn lookup_in(file: &Path, name: &str) -> Option<String> {
        let contents = std::fs::read_to_string(file).ok()?;
        last_value(&contents, name).map(str::to_owned)
    }

    /// Later lines override earlier ones, as in a shell.
    fn last_value<'a>(contents: &'a str, name: &str) -> Option<&'a str> {
        parse_assignments(contents)
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value)
            .last()
    }

    /// Reads `KEY=value` lines. Blank lines and `#` comments are skipped, an optional
    /// `export ` prefix is accepted, and one pair of surrounding quotes is removed from
    /// values. There is no escaping or variable expansion.
    fn parse_assignments(contents: &str) -> impl Iterator<Item = (&str, &str)> {
        contents.lines().filter_map(parse_line)
    }

    fn parse_line(line: &str) -> Option<(&str, &str)> {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            return None;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let (key, value) = line.split_once('=')?;
        let key = key.trim();
        if key.is_empty() {
            return None;
        }
        Some((key, unquote(value.trim())))
    }

    fn unquote(value: &str) -> &str {
        for quote in ['"', '\''] {
            let inner = value
                .strip_prefix(quote)
                .and_then(|rest| rest.strip_suffix(quote));
            if let Some(inner) = inner {
                return inner;
            }
        }
        value
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn value_of(contents: &str, name: &str) -> Option<String> {
            last_value(contents, name).map(str::to_owned)
        }

        #[test]
        fn reads_plain_exported_and_quoted_assignments() {
            let contents = "PLAIN=one\nexport EXPORTED=two\nDOUBLE=\"three\"\nSINGLE='four'\n";

            assert_eq!(value_of(contents, "PLAIN").as_deref(), Some("one"));
            assert_eq!(value_of(contents, "EXPORTED").as_deref(), Some("two"));
            assert_eq!(value_of(contents, "DOUBLE").as_deref(), Some("three"));
            assert_eq!(value_of(contents, "SINGLE").as_deref(), Some("four"));
        }

        #[test]
        fn skips_comments_blank_lines_and_lines_without_an_assignment() {
            let contents = "# COMMENTED=no\n\n   \nnot an assignment\n=missing-key\nKEPT=yes\n";

            assert_eq!(parse_assignments(contents).count(), 1);
            assert_eq!(value_of(contents, "KEPT").as_deref(), Some("yes"));
        }

        #[test]
        fn keeps_equals_signs_inside_values_and_trims_whitespace() {
            let contents = "  TOKEN = abc=def==  \n";

            assert_eq!(value_of(contents, "TOKEN").as_deref(), Some("abc=def=="));
        }

        #[test]
        fn leaves_mismatched_quotes_alone() {
            let contents = "HALF=\"open\nMIXED=\"both'\n";

            assert_eq!(value_of(contents, "HALF").as_deref(), Some("\"open"));
            assert_eq!(value_of(contents, "MIXED").as_deref(), Some("\"both'"));
        }

        #[test]
        fn the_last_assignment_of_a_repeated_key_wins() {
            let contents = "KEY=first\nKEY=second\n";

            assert_eq!(value_of(contents, "KEY").as_deref(), Some("second"));
        }

        #[test]
        fn a_missing_file_has_no_values() {
            let missing = std::env::temp_dir().join("hotkey-no-such-development-file");

            assert_eq!(lookup_in(&missing, "ANYTHING"), None);
        }

        #[test]
        fn reads_a_value_from_a_file() -> Result<(), std::io::Error> {
            let file = std::env::temp_dir().join(format!(
                "hotkey-development-file-{}.env",
                std::process::id()
            ));
            std::fs::write(&file, "FROM_FILE=value\n")?;

            let found = lookup_in(&file, "FROM_FILE");
            let absent = lookup_in(&file, "OTHER");
            std::fs::remove_file(&file)?;

            assert_eq!(found.as_deref(), Some("value"));
            assert_eq!(absent, None);
            Ok(())
        }
    }
}
