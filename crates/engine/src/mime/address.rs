//! Email addresses, and reading the recipient lists a person types.
use std::fmt;

/// The most recipients one typed list may hold. Providers cap recipients per
/// message anyway, and a longer list typed into one field is far more likely a
/// paste mistake than intent; refusing it early avoids a send the provider refuses.
pub const MAX_RECIPIENTS: usize = 100;

/// One mailbox: an optional display name and an address (`local@domain`).
///
/// `Debug` deliberately prints neither field: both are personal data.
#[derive(Clone, PartialEq, Eq)]
pub struct Address {
    pub name: Option<String>,
    pub address: String,
}

impl fmt::Debug for Address {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Address")
            .field("has_name", &self.name.is_some())
            .finish_non_exhaustive()
    }
}

/// Why a typed recipient list was not accepted. The message never echoes what
/// was typed, so it is safe to log and to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressError {
    /// The entry at this zero-based position (counting non-empty entries only) is
    /// not a valid address.
    Invalid { position: usize },
    /// The list holds more than [`MAX_RECIPIENTS`] addresses.
    TooMany,
}

impl fmt::Display for AddressError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid { position } => {
                write!(
                    formatter,
                    "recipient {} is not a valid address",
                    position + 1
                )
            }
            Self::TooMany => write!(formatter, "more than {MAX_RECIPIENTS} recipients"),
        }
    }
}

impl std::error::Error for AddressError {}

/// Reads a recipient list as typed into To, Cc or Bcc.
///
/// Entries are separated by commas or semicolons, and each is `Name <a@b.c>`,
/// `"Last, First" <a@b.c>` or a bare `a@b.c`. Surrounding whitespace and empty
/// entries are ignored, so `"a@b.c, "` is one recipient.
///
/// # Errors
/// [`AddressError::Invalid`] for the first entry whose address does not have
/// exactly one `@` between a non-empty local part and domain, or contains
/// whitespace, control characters, angle brackets or other address delimiters
/// (`,;:"()\`), or whose angle brackets are not closed; [`AddressError::TooMany`]
/// for more than [`MAX_RECIPIENTS`] entries.
pub fn parse_address_list(text: &str) -> Result<Vec<Address>, AddressError> {
    let mut addresses = Vec::new();
    let non_empty_entries = split_entries(text)
        .into_iter()
        .map(str::trim)
        .filter(|entry| !entry.is_empty());
    for (position, entry) in non_empty_entries.enumerate() {
        if addresses.len() == MAX_RECIPIENTS {
            return Err(AddressError::TooMany);
        }
        let address = parse_entry(entry).ok_or(AddressError::Invalid { position })?;
        addresses.push(address);
    }
    Ok(addresses)
}

/// Writes addresses the way a person types them, so [`parse_address_list`] reads
/// them back unchanged: `Name <a@b.c>`, quoting names that hold punctuation.
pub fn format_address_list(addresses: &[Address]) -> String {
    let entries: Vec<String> = addresses.iter().map(format_address).collect();
    entries.join(", ")
}

fn format_address(address: &Address) -> String {
    let Some(name) = &address.name else {
        return address.address.clone();
    };
    let is_plain = name
        .chars()
        .all(|character| character.is_alphanumeric() || character == ' ');
    if is_plain {
        return format!("{name} <{}>", address.address);
    }
    let mut quoted = String::with_capacity(name.len() + 2);
    quoted.push('"');
    for character in name.chars() {
        if matches!(character, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    format!("{quoted} <{}>", address.address)
}

/// Whether `address` is acceptable as an addr-spec: exactly one `@` with
/// non-empty text on both sides, and no character for which
/// [`is_forbidden_in_address`] holds. This is deliberately looser than RFC 5322
/// (it accepts internationalised addresses and leaves deliverability to the
/// provider) but strict about everything that could break the header it is
/// written into.
pub(super) fn is_valid_address(address: &str) -> bool {
    if address.chars().any(is_forbidden_in_address) {
        return false;
    }
    let mut parts = address.split('@');
    let (Some(local_part), Some(domain), None) = (parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !local_part.is_empty() && !domain.is_empty()
}

/// Characters an address may not contain: whitespace and control characters
/// (header injection and folding), and the punctuation that delimits addresses,
/// lists, groups, comments and quoted strings in an address header. Only quoted
/// local parts (`"a b"@c.d`) legitimately use these, and they are not supported.
pub(super) fn is_forbidden_in_address(character: char) -> bool {
    character.is_whitespace()
        || character.is_control()
        || matches!(
            character,
            '<' | '>' | ',' | ';' | ':' | '"' | '(' | ')' | '\\'
        )
}

/// Splits on commas and semicolons that are outside double quotes and angle
/// brackets, so `"Last, First" <a@b.c>` stays one entry.
fn split_entries(text: &str) -> Vec<&str> {
    let mut entries = Vec::new();
    let mut entry_start = 0;
    let mut in_quotes = false;
    let mut in_angle_brackets = false;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if in_quotes => escaped = true,
            '"' if !in_angle_brackets => in_quotes = !in_quotes,
            '<' if !in_quotes => in_angle_brackets = true,
            '>' if !in_quotes => in_angle_brackets = false,
            ',' | ';' if !in_quotes && !in_angle_brackets => {
                entries.push(&text[entry_start..index]);
                entry_start = index + character.len_utf8();
            }
            _ => {}
        }
    }
    entries.push(&text[entry_start..]);
    entries
}

/// Reads one trimmed, non-empty entry: `Name <address>` or a bare address.
fn parse_entry(entry: &str) -> Option<Address> {
    let Some(open_bracket) = find_unquoted(entry, '<') else {
        return is_valid_address(entry).then(|| Address {
            name: None,
            address: entry.to_owned(),
        });
    };
    let after_open_bracket = &entry[open_bracket + 1..];
    let close_bracket = after_open_bracket.find('>')?;
    let address = after_open_bracket[..close_bracket].trim();
    let trailing_text = &after_open_bracket[close_bracket + 1..];
    if !trailing_text.trim().is_empty() || !is_valid_address(address) {
        return None;
    }
    Some(Address {
        name: display_name(&entry[..open_bracket]),
        address: address.to_owned(),
    })
}

/// The byte index of the first `wanted` outside double quotes.
fn find_unquoted(text: &str, wanted: char) -> Option<usize> {
    let mut in_quotes = false;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if in_quotes && character == '\\' {
            escaped = true;
        } else if character == '"' {
            in_quotes = !in_quotes;
        } else if !in_quotes && character == wanted {
            return Some(index);
        }
    }
    None
}

/// The display name typed before `<`: unquoted and unescaped when quoted, with
/// control characters (a pasted line break, say) turned into spaces.
fn display_name(typed: &str) -> Option<String> {
    let typed = typed.trim();
    let unquoted = match typed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        Some(quoted) => unescape_quoted(quoted),
        None => typed.to_owned(),
    };
    let cleaned: String = unquoted
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned.to_owned())
    }
}

/// Removes the backslashes of a quoted string's quoted-pairs (`\"` is `"`).
fn unescape_quoted(quoted: &str) -> String {
    let mut unescaped = String::with_capacity(quoted.len());
    let mut characters = quoted.chars();
    while let Some(character) = characters.next() {
        if character == '\\' {
            if let Some(escaped) = characters.next() {
                unescaped.push(escaped);
            }
        } else {
            unescaped.push(character);
        }
    }
    unescaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str, address: &str) -> Address {
        Address {
            name: Some(name.to_owned()),
            address: address.to_owned(),
        }
    }

    fn bare(address: &str) -> Address {
        Address {
            name: None,
            address: address.to_owned(),
        }
    }

    #[test]
    fn names_quoted_names_and_bare_addresses_are_read() {
        let parsed = parse_address_list(
            "Ana Silva <ana@example.test>, \"Silva, Ben\" <ben@example.test>; cy@example.test",
        );
        assert_eq!(
            parsed,
            Ok(vec![
                named("Ana Silva", "ana@example.test"),
                named("Silva, Ben", "ben@example.test"),
                bare("cy@example.test"),
            ])
        );
    }

    #[test]
    fn formatted_lists_read_back_unchanged() {
        let addresses = vec![
            named("Ana Silva", "ana@example.test"),
            named("Silva, \"Ben\" \\ Jr.", "ben@example.test"),
            named("Zoë", "zoe@example.test"),
            bare("cy@example.test"),
        ];
        let formatted = format_address_list(&addresses);
        assert_eq!(parse_address_list(&formatted), Ok(addresses));
        assert_eq!(format_address_list(&[]), "");
    }

    #[test]
    fn whitespace_and_empty_entries_are_ignored() {
        assert_eq!(
            parse_address_list("  ,ana@example.test ,, ;  < ben@example.test > ,"),
            Ok(vec![bare("ana@example.test"), bare("ben@example.test")])
        );
        assert_eq!(parse_address_list(""), Ok(Vec::new()));
        assert_eq!(parse_address_list(" , ; "), Ok(Vec::new()));
    }

    #[test]
    fn escaped_quotes_and_non_ascii_names_are_kept() {
        assert_eq!(
            parse_address_list(
                r#""Ana \"Nana\" Silva" <ana@example.test>, José Núñez <jose@example.test>"#
            ),
            Ok(vec![
                named("Ana \"Nana\" Silva", "ana@example.test"),
                named("José Núñez", "jose@example.test"),
            ])
        );
    }

    #[test]
    fn an_empty_name_is_no_name() {
        assert_eq!(
            parse_address_list("\"\" <ana@example.test>, <ben@example.test>"),
            Ok(vec![bare("ana@example.test"), bare("ben@example.test")])
        );
    }

    #[test]
    fn malformed_addresses_are_rejected_with_their_position() {
        let cases = [
            ("ana", 0),
            ("@example.test", 0),
            ("ana@", 0),
            ("ana@@example.test", 0),
            ("ana@b@example.test", 0),
            ("ok@example.test, ana silva@example.test", 1),
            ("ok@example.test; Ana Silva ana@example.test", 1),
            ("Ana <ana@example.test", 0),
            ("Ana <ana@example.test> extra", 0),
            ("Ana <ana\t@example.test>", 0),
            ("ana\u{7}@example.test", 0),
            ("a, b@example.test", 0),
            ("<<ana@example.test>>", 0),
            ("a\"b@example.test", 0),
            ("Ana <ana:x@example.test>", 0),
            ("Ana <ana(x)@example.test>", 0),
        ];
        for (typed, position) in cases {
            assert_eq!(
                parse_address_list(typed),
                Err(AddressError::Invalid { position }),
                "{typed:?}"
            );
        }
    }

    #[test]
    fn at_most_one_hundred_recipients_are_accepted() {
        let addresses: Vec<String> = (0..MAX_RECIPIENTS)
            .map(|index| format!("person{index}@example.test"))
            .collect();
        let at_limit = addresses.join(", ");
        assert_eq!(
            parse_address_list(&at_limit).map(|list| list.len()),
            Ok(100)
        );

        let over_limit = format!("{at_limit}, one-more@example.test");
        assert_eq!(parse_address_list(&over_limit), Err(AddressError::TooMany));
    }

    #[test]
    fn errors_and_debug_output_never_echo_the_text() {
        let error = parse_address_list("secret-person").expect_err("invalid");
        assert!(!error.to_string().contains("secret"));

        let address = named("Secret Name", "secret@example.test");
        let debug = format!("{address:?}");
        assert!(
            !debug.contains("Secret") && !debug.contains("secret"),
            "{debug}"
        );
    }
}
