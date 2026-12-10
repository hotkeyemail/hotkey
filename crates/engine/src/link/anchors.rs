use std::collections::{HashMap, HashSet};

use crate::intent::links::{is_public_https, links};

const OPENING: &str = "<a href=\"";
const CLOSING: &str = "</a>";

pub(super) struct Anchor {
    pub(super) url: String,
    pub(super) label: String,
}

pub(super) fn in_html(html: &str) -> Vec<Anchor> {
    let reduced = ammonia::Builder::default()
        .tags(HashSet::from(["a"]))
        .clean_content_tags(HashSet::from(["script", "style", "title", "blockquote"]))
        .generic_attributes(HashSet::new())
        .tag_attributes(HashMap::from([("a", HashSet::from(["href"]))]))
        .url_schemes(HashSet::from(["https"]))
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None)
        .clean(html)
        .to_string();
    reduced
        .split(OPENING)
        .skip(1)
        .filter_map(|rest| {
            let (href, rest) = rest.split_once('"')?;
            let (_, rest) = rest.split_once('>')?;
            let (label, _) = rest.split_once(CLOSING)?;
            let url = unescape(href);
            is_public_https(&url).then(|| Anchor {
                url,
                label: collapse(&unescape(label)),
            })
        })
        .collect()
}

pub(super) fn in_text(text: &str) -> Vec<Anchor> {
    links(text)
        .into_iter()
        .map(|link| {
            let before = &text[..link.at];
            let (earlier, own) = before.rsplit_once('\n').unwrap_or(("", before));
            let mut label = collapse(own.trim_matches([' ', '<', '(', '[']));
            if label.is_empty() {
                label = earlier
                    .lines()
                    .rev()
                    .map(str::trim)
                    .find(|line| !line.is_empty())
                    .filter(|line| !line.contains("://"))
                    .map(collapse)
                    .unwrap_or_default();
            }
            Anchor {
                url: link.url,
                label,
            }
        })
        .collect()
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::{in_html, in_text};

    fn pairs(anchors: Vec<super::Anchor>) -> Vec<(String, String)> {
        anchors
            .into_iter()
            .map(|anchor| (anchor.url, anchor.label))
            .collect()
    }

    #[test]
    fn reads_the_address_and_words_of_each_https_anchor() {
        let html = r#"<style>a{}</style><p>Hi <a class="b" href="https://example.com/v?a=1&amp;b=2">
<span>Verify</span> <b>email</b></a></p><a href="http://example.com/plain">Plain</a>
<a href="https://127.0.0.1/x">Local</a><a href="mailto:a@example.com">Mail</a>"#;
        assert_eq!(
            pairs(in_html(html)),
            [(
                "https://example.com/v?a=1&b=2".to_owned(),
                "Verify email".to_owned()
            )]
        );
    }

    #[test]
    fn quoted_history_and_markup_shaped_text_add_no_links() {
        let html = r#"<p>&lt;a href="https://example.com/typed"&gt;x&lt;/a&gt;</p>
<blockquote><a href="https://example.com/quoted">Confirm</a></blockquote>"#;
        assert!(in_html(html).is_empty());
    }

    #[test]
    fn a_lone_address_takes_the_line_above_as_its_words() {
        assert_eq!(
            pairs(in_text(
                "Confirm your email\n\nhttps://example.com/c\nDocs: https://example.com/d"
            )),
            [
                (
                    "https://example.com/c".to_owned(),
                    "Confirm your email".to_owned()
                ),
                ("https://example.com/d".to_owned(), "Docs:".to_owned()),
            ]
        );
    }
}
