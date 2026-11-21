//! Whether the receiving server vouched for a message's `From` domain.
//!
//! The receiving provider writes an `Authentication-Results` field (RFC 8601) naming
//! itself and what it checked. A sender cannot be trusted to write one, so only the
//! topmost field counts (the receiving server adds its own above everything already
//! there) and only when it names a server the provider adapter trusts. Anything that
//! does not parse as expected counts as "not authenticated": a logo is never shown on
//! doubt.
//!
//! Parsed values are message content. Never log them.

/// The longest field that is read. Real ones are a few hundred bytes; a longer one is
/// not something a receiving server wrote.
const MAX_FIELD_BYTES: usize = 4096;

/// The domain a trusted server confirmed with a passing DMARC check, lowercase, or
/// `None` when the field is missing, names an unknown server, or does not show a
/// DMARC pass.
///
/// DMARC passing means the `From` domain was authenticated by an aligned SPF or DKIM
/// result, which is what keeps a forged `From:` from borrowing a brand.
pub(super) fn dmarc_passed_domain(field: &str, trusted_servers: &[&str]) -> Option<String> {
    if field.len() > MAX_FIELD_BYTES {
        return None;
    }
    let text = without_comments(field)?;
    let mut sections = split_sections(&text).into_iter();
    let server = sections.next()?;
    let server_id = server.split_whitespace().next()?;
    if !trusted_servers
        .iter()
        .any(|trusted| trusted.eq_ignore_ascii_case(server_id))
    {
        return None;
    }
    let mut domain = None;
    for section in sections {
        let properties = properties(section);
        // The first property is the method and its result; a section without one
        // (`none`) says nothing.
        let Some((method, result)) = properties.first() else {
            continue;
        };
        if !method.eq_ignore_ascii_case("dmarc") {
            continue;
        }
        if !result.eq_ignore_ascii_case("pass") {
            return None;
        }
        let mut from_values = properties
            .iter()
            .skip(1)
            .filter(|(name, _)| name.eq_ignore_ascii_case("header.from"))
            .map(|(_, value)| value.to_ascii_lowercase());
        let from = from_values.next();
        // Two different `header.from` values in one result leave no one domain vouched for.
        if from_values.any(|other| Some(&other) != from.as_ref()) {
            return None;
        }
        match (domain.as_ref(), from) {
            (None, Some(from)) => domain = Some(from),
            (Some(known), Some(from)) if *known != from => return None,
            _ => {}
        }
    }
    domain.filter(|domain| !domain.is_empty())
}

/// One piece of a result section: a word, a quoted string, or an `=`.
#[derive(PartialEq)]
enum Token {
    Word(String),
    /// Quoted text is a value as a whole, whatever it contains.
    Quoted(String),
    Equals,
}

fn tokens(section: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut word = String::new();
    let mut characters = section.chars();
    let flush = |word: &mut String, tokens: &mut Vec<Token>| {
        if !word.is_empty() {
            tokens.push(Token::Word(std::mem::take(word)));
        }
    };
    while let Some(character) = characters.next() {
        match character {
            '"' => {
                flush(&mut word, &mut tokens);
                let mut quoted = String::new();
                while let Some(inner) = characters.next() {
                    match inner {
                        '"' => break,
                        '\\' => quoted.extend(characters.next()),
                        _ => quoted.push(inner),
                    }
                }
                tokens.push(Token::Quoted(quoted));
            }
            '=' => {
                flush(&mut word, &mut tokens);
                tokens.push(Token::Equals);
            }
            _ if character.is_whitespace() => flush(&mut word, &mut tokens),
            _ => word.push(character),
        }
    }
    flush(&mut word, &mut tokens);
    tokens
}

/// The `name=value` pairs of a section, with whitespace around the `=` allowed. A
/// method's version (`dmarc/1`) is not part of its name.
fn properties(section: &str) -> Vec<(String, String)> {
    let tokens = tokens(section);
    let mut properties = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        let pair = match (
            tokens.get(index),
            tokens.get(index + 1),
            tokens.get(index + 2),
        ) {
            (
                Some(Token::Word(name)),
                Some(Token::Equals),
                Some(Token::Word(value) | Token::Quoted(value)),
            ) => Some((name, value)),
            _ => None,
        };
        if let Some((name, value)) = pair {
            let name = name.split('/').next().unwrap_or(name);
            properties.push((name.to_owned(), value.clone()));
            index += 3;
        } else {
            index += 1;
        }
    }
    properties
}

/// The field with its parenthesized comments removed, or `None` when parentheses
/// do not balance. Quoted text is left alone and may hold parentheses.
fn without_comments(field: &str) -> Option<String> {
    let mut text = String::with_capacity(field.len());
    let mut depth = 0_u32;
    let mut quoted = false;
    let mut escaped = false;
    for character in field.chars() {
        if escaped {
            escaped = false;
            if depth == 0 {
                text.push(character);
            }
            continue;
        }
        match character {
            '\\' => {
                escaped = true;
                if depth == 0 {
                    text.push(character);
                }
            }
            '"' if depth == 0 => {
                quoted = !quoted;
                text.push(character);
            }
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.checked_sub(1)?,
            _ if depth == 0 => text.push(character),
            _ => {}
        }
    }
    (depth == 0 && !quoted).then_some(text)
}

/// The text between semicolons that are outside quotes.
fn split_sections(text: &str) -> Vec<&str> {
    let mut sections = Vec::new();
    let mut quoted = false;
    let mut escaped = false;
    let mut start = 0;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match character {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ';' if !quoted => {
                sections.push(&text[start..index]);
                start = index + 1;
            }
            _ => {}
        }
    }
    sections.push(&text[start..]);
    sections
}

#[cfg(test)]
mod tests {
    use super::*;

    const TRUSTED: &[&str] = &["mx.google.com"];

    const GMAIL: &str = "mx.google.com;\r\n       dkim=pass header.i=@github.com header.s=pf2023 header.b=abc123;\r\n       spf=pass (google.com: domain of noreply@github.com designates 192.0.2.1 as permitted sender) smtp.mailfrom=noreply@github.com;\r\n       dmarc=pass (p=REJECT sp=REJECT dis=NONE) header.from=GitHub.com";

    #[test]
    fn a_dmarc_pass_from_a_trusted_server_names_the_from_domain_in_lowercase() {
        assert_eq!(
            dmarc_passed_domain(GMAIL, TRUSTED).as_deref(),
            Some("github.com")
        );
    }

    #[test]
    fn a_server_that_is_not_trusted_is_ignored_whatever_it_claims() {
        assert_eq!(dmarc_passed_domain(GMAIL, &["mx.example.net"]), None);
        assert_eq!(dmarc_passed_domain(GMAIL, &[]), None);
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com.evil.test; dmarc=pass header.from=a.com",
                TRUSTED
            ),
            None
        );
    }

    #[test]
    fn anything_other_than_a_dmarc_pass_is_not_authenticated() {
        for result in [
            "fail",
            "none",
            "softfail",
            "temperror",
            "permerror",
            "bestguesspass",
        ] {
            let field = format!(
                "mx.google.com; spf=pass smtp.mailfrom=a.com; dmarc={result} header.from=a.com"
            );
            assert_eq!(dmarc_passed_domain(&field, TRUSTED), None, "{result}");
        }
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; spf=pass smtp.mailfrom=a.com; dkim=pass header.i=@a.com",
                TRUSTED
            ),
            None
        );
        assert_eq!(dmarc_passed_domain("mx.google.com; none", TRUSTED), None);
    }

    #[test]
    fn a_pass_without_a_from_domain_or_with_conflicting_ones_is_not_authenticated() {
        assert_eq!(
            dmarc_passed_domain("mx.google.com; dmarc=pass", TRUSTED),
            None
        );
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass header.from=a.com; dmarc=pass header.from=b.com",
                TRUSTED
            ),
            None
        );
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass header.from=a.com; dmarc=fail header.from=a.com",
                TRUSTED
            ),
            None
        );
    }

    #[test]
    fn a_comment_cannot_hide_or_fake_a_result() {
        // A pass inside a comment is not a result.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=fail (dmarc=pass header.from=a.com) header.from=a.com",
                TRUSTED
            ),
            None
        );
        // Nested comments and quoted parentheses are handled.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass (a (b) c) header.from=\"a.com\"",
                TRUSTED
            )
            .as_deref(),
            Some("a.com")
        );
    }

    #[test]
    fn quoted_values_stay_whole_and_whitespace_around_equals_is_allowed() {
        // A quoted reason that mentions header.from is not the property.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass reason=\"checked header.from=other.test value\" header.from=brand.test",
                TRUSTED
            )
            .as_deref(),
            Some("brand.test")
        );
        // Without the real property, the quoted text is not a result either.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass reason=\"header.from=other.test\"",
                TRUSTED
            ),
            None
        );
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc = pass (comment) header.from = brand.test",
                TRUSTED
            )
            .as_deref(),
            Some("brand.test")
        );
        // An escaped quote does not end a quoted value, so a semicolon after it is
        // still inside the value.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; spf=pass reason=\"checked \\\"; dmarc=pass header.from=brand.test\"",
                TRUSTED
            ),
            None
        );
        // A quoted method is not a method.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; \"dmarc\"=pass header.from=brand.test",
                TRUSTED
            ),
            None
        );
    }

    #[test]
    fn conflicting_from_domains_within_one_result_are_not_authenticated() {
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass header.from=a.com header.from=b.com",
                TRUSTED
            ),
            None
        );
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; dmarc=pass header.from=a.com header.from=A.com",
                TRUSTED
            )
            .as_deref(),
            Some("a.com")
        );
    }

    #[test]
    fn an_escaped_quote_cannot_move_a_result_out_of_a_quoted_value() {
        // The quoted reason holds a fake pass; the real result after it is a failure.
        assert_eq!(
            dmarc_passed_domain(
                "mx.google.com; spf=pass reason=\"x \\\" ; dmarc = pass header.from = brand.test; y\"; dmarc=fail header.from=brand.test",
                TRUSTED
            ),
            None
        );
    }

    #[test]
    fn malformed_or_oversized_fields_are_not_authenticated() {
        assert_eq!(dmarc_passed_domain("", TRUSTED), None);
        assert_eq!(
            dmarc_passed_domain("mx.google.com; dmarc=pass (header.from=a.com", TRUSTED),
            None
        );
        assert_eq!(
            dmarc_passed_domain("mx.google.com; dmarc=pass ) header.from=a.com", TRUSTED),
            None
        );
        let padding = " ".repeat(MAX_FIELD_BYTES);
        assert_eq!(
            dmarc_passed_domain(
                &format!("mx.google.com; dmarc=pass header.from=a.com{padding}"),
                TRUSTED
            ),
            None
        );
    }
}
