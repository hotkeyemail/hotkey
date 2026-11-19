//! The short plain-text preview shown beside a message in a list.

/// The most characters a snippet holds. Keep in step with migration 0012.
pub(super) const MAX_SNIPPET_CHARS: usize = 200;

/// The first words of `body`, for a list row: quoted lines (`> ...`) are skipped,
/// runs of whitespace become one space, and the result holds at most
/// [`MAX_SNIPPET_CHARS`] characters. Returns an empty string for an empty body.
///
/// Message content: never log the result.
pub(super) fn snippet_of(body: &str) -> String {
    let mut snippet = String::new();
    let unquoted_words = body
        .lines()
        .filter(|line| !line.trim_start().starts_with('>'))
        .flat_map(str::split_whitespace);
    for word in unquoted_words {
        if !snippet.is_empty() {
            snippet.push(' ');
        }
        snippet.push_str(word);
        if snippet.chars().count() >= MAX_SNIPPET_CHARS {
            break;
        }
    }
    snippet.chars().take(MAX_SNIPPET_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whitespace_collapses_and_quoted_lines_are_skipped() {
        let body = "Hi Ana,\r\n\r\n> an older reply\r\n  See you   at ten.\n";
        assert_eq!(snippet_of(body), "Hi Ana, See you at ten.");
    }

    #[test]
    fn a_long_body_is_cut_to_the_bound_on_a_character_boundary() {
        let body = "\u{e9}".repeat(MAX_SNIPPET_CHARS * 3);
        let snippet = snippet_of(&body);
        assert_eq!(snippet.chars().count(), MAX_SNIPPET_CHARS);
    }

    #[test]
    fn an_empty_body_has_an_empty_snippet() {
        assert_eq!(snippet_of(""), "");
        assert_eq!(snippet_of("> only a quote"), "");
    }
}
