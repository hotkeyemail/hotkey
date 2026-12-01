//! Finding a site's icon: tokenize the page head for `<link rel=icon>` candidates.

use std::cell::RefCell;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use url::Url;

use crate::raster::OUTPUT_SIZE;

/// How many candidate URLs one lookup may try.
pub const MAX_CANDIDATES: usize = 4;
const MAX_URL_BYTES: usize = 2_048;
/// `apple-touch-icon` without `sizes` is conventionally 180 px.
const APPLE_DEFAULT_SIZE: u32 = 180;
/// A vector icon is sharp at the output size, so it ranks below only bitmaps at least
/// that large.
const VECTOR_SIZE: u32 = OUTPUT_SIZE - 1;

struct RawLink {
    href: String,
    declared: u32,
    vector: bool,
}

#[derive(Default)]
struct Collector {
    links: RefCell<Vec<RawLink>>,
    base: RefCell<Option<String>>,
}

/// The largest edge declared by a `sizes` value such as `32x32 180x180`. `any` is 0.
fn declared_size(sizes: &str) -> u32 {
    sizes
        .split_whitespace()
        .filter_map(|token| {
            let (width, height) = token.split_once(['x', 'X'])?;
            Some(width.parse::<u32>().ok()?.min(height.parse::<u32>().ok()?))
        })
        .max()
        .unwrap_or(0)
}

impl Collector {
    fn consider_link(&self, attrs: &[(String, String)]) {
        let get = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        };
        let (Some(rel), Some(href)) = (get("rel"), get("href")) else {
            return;
        };
        let rel = rel.to_ascii_lowercase();
        let tokens: Vec<&str> = rel.split_whitespace().collect();
        let apple = tokens
            .iter()
            .any(|token| matches!(*token, "apple-touch-icon" | "apple-touch-icon-precomposed"));
        let icon = tokens.contains(&"icon");
        if !(apple || icon) || href.trim().is_empty() {
            return;
        }
        let is_svg = get("type").is_some_and(|kind| kind.eq_ignore_ascii_case("image/svg+xml"))
            || href
                .split(['?', '#'])
                .next()
                .is_some_and(|path| path.to_ascii_lowercase().ends_with(".svg"));
        let declared = match (get("sizes").map(declared_size), apple) {
            _ if is_svg => VECTOR_SIZE,
            (Some(size), _) if size > 0 => size,
            (_, true) => APPLE_DEFAULT_SIZE,
            _ => 0,
        };
        self.links.borrow_mut().push(RawLink {
            href: href.trim().to_owned(),
            declared,
            vector: is_svg,
        });
    }
}

impl TokenSink for Collector {
    type Handle = ();

    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<()> {
        if let Token::TagToken(tag) = token
            && tag.kind == TagKind::StartTag
        {
            let name: &str = &tag.name;
            if name == "script" {
                return TokenSinkResult::RawData(html5ever::tokenizer::states::RawKind::ScriptData);
            }
            if name == "style" {
                return TokenSinkResult::RawData(html5ever::tokenizer::states::RawKind::Rawtext);
            }
            if name == "link" || name == "base" {
                let attrs: Vec<(String, String)> = tag
                    .attrs
                    .iter()
                    .map(|attr| {
                        (
                            AsRef::<str>::as_ref(&attr.name.local).to_ascii_lowercase(),
                            attr.value.to_string(),
                        )
                    })
                    .collect();
                if name == "link" {
                    self.consider_link(&attrs);
                } else if self.base.borrow().is_none()
                    && let Some((_, href)) = attrs.iter().find(|(key, _)| key == "href")
                {
                    *self.base.borrow_mut() = Some(href.clone());
                }
            }
        }
        TokenSinkResult::Continue
    }
}

fn is_fetchable(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https") && url.as_str().len() <= MAX_URL_BYTES
}

fn bounded_base(page: &Url) -> Url {
    let mut base = page.clone();
    base.set_query(None);
    base.set_fragment(None);
    if base.as_str().len() > MAX_URL_BYTES {
        base.set_path("/");
    }
    base
}

fn resolve(base: &Url, href: &str) -> Option<Url> {
    if href.len() > MAX_URL_BYTES {
        return None;
    }
    base.join(href).ok().filter(is_fetchable)
}

/// Icon URLs to try for a page, best first, at most [`MAX_CANDIDATES`].
///
/// Candidates are ordered by their declared size, largest first, then the
/// conventional `/apple-touch-icon.png` and `/favicon.ico` are appended when the
/// page did not name them. `page` is the URL the HTML was finally served from.
#[must_use]
pub fn candidates(html: &[u8], page: &Url) -> Vec<Url> {
    let collector = Collector::default();
    let tokenizer = Tokenizer::new(collector, TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(&String::from_utf8_lossy(html)));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    let collector = tokenizer.sink;

    let page = bounded_base(page);
    let base = collector
        .base
        .borrow()
        .as_deref()
        .and_then(|href| resolve(&page, href))
        .unwrap_or_else(|| page.clone());
    let mut links = collector.links.into_inner();
    links.sort_by_key(|link| std::cmp::Reverse((link.declared, link.vector)));

    let linked = links
        .iter()
        .filter_map(|link| Some((resolve(&base, &link.href)?, link.vector)));
    let conventional = ["/apple-touch-icon.png", "/favicon.ico"]
        .into_iter()
        .filter_map(|path| Some((resolve(&page, path)?, false)));
    choose(linked.chain(conventional))
}

/// The first [`MAX_CANDIDATES`] distinct URLs, keeping the last place for a bitmap when
/// vector icons, which may all be refused, would take every one.
fn choose(ranked: impl Iterator<Item = (Url, bool)>) -> Vec<Url> {
    let mut urls: Vec<Url> = Vec::new();
    let mut has_bitmap = false;
    for (url, vector) in ranked {
        let is_last = urls.len() + 1 == MAX_CANDIDATES;
        if urls.contains(&url) || (is_last && vector && !has_bitmap) {
            continue;
        }
        has_bitmap |= !vector;
        urls.push(url);
        if urls.len() == MAX_CANDIDATES {
            break;
        }
    }
    urls
}

#[cfg(test)]
mod tests {
    use url::Url;

    use super::{MAX_CANDIDATES, candidates, declared_size};

    fn page() -> Url {
        Url::parse("https://www.example.com/start/").expect("synthetic url")
    }

    fn found(html: &str) -> Vec<String> {
        candidates(html.as_bytes(), &page())
            .into_iter()
            .map(|url| url.to_string())
            .collect()
    }

    #[test]
    fn orders_by_declared_size_then_adds_the_conventional_paths() {
        let html = r#"<html><head>
            <link rel="icon" href="/small.png" sizes="16x16">
            <link rel="apple-touch-icon" href="/touch.png">
            <link rel="shortcut icon" href="big.png" sizes="32x32 192x192">
        </head></html>"#;
        assert_eq!(
            found(html),
            vec![
                "https://www.example.com/start/big.png",
                "https://www.example.com/touch.png",
                "https://www.example.com/small.png",
                "https://www.example.com/apple-touch-icon.png",
            ]
        );
    }

    #[test]
    fn falls_back_to_the_conventional_paths_when_the_page_names_none() {
        assert_eq!(
            found("<html><head><title>x</title></head></html>"),
            vec![
                "https://www.example.com/apple-touch-icon.png",
                "https://www.example.com/favicon.ico"
            ]
        );
        assert_eq!(found("not html at all \u{0}\u{1}").len(), 2);
        assert_eq!(found("").len(), 2);
    }

    #[test]
    fn skips_monochrome_masks_and_unrelated_links() {
        let html = r##"<link rel="mask-icon" href="/mask.svg" color="#000">
            <link rel="stylesheet" href="/site.css">
            <link rel="icon">
            <link href="/norel.png">"##;
        assert_eq!(
            found(html),
            vec![
                "https://www.example.com/apple-touch-icon.png",
                "https://www.example.com/favicon.ico"
            ]
        );
    }

    #[test]
    fn ranks_a_vector_icon_above_small_bitmaps_and_below_large_ones() {
        let html = r#"<link rel="icon" href="/32.png" sizes="32x32">
            <link rel="icon" type="image/svg+xml" href="/logo" sizes="any">
            <link rel="icon" href="/192.png" sizes="192x192">
            <link rel="icon" href="/also.svg?v=2">"#;
        assert_eq!(
            found(html),
            vec![
                "https://www.example.com/192.png",
                "https://www.example.com/logo",
                "https://www.example.com/also.svg?v=2",
                "https://www.example.com/32.png",
            ]
        );
    }

    #[test]
    fn a_vector_icon_beats_a_bitmap_just_under_the_output_size() {
        let urls = found(
            r#"<link rel="icon" href="/127.png" sizes="127x127">
            <link rel="icon" href="/icon.svg">
            <link rel="icon" href="/128.png" sizes="128x128">"#,
        );
        assert_eq!(
            urls[..3],
            [
                "https://www.example.com/128.png",
                "https://www.example.com/icon.svg",
                "https://www.example.com/127.png",
            ]
        );
    }

    #[test]
    fn vector_icons_leave_room_for_a_bitmap() {
        let mut html: String = (0..5)
            .map(|index| format!(r#"<link rel="icon" href="/{index}.svg">"#))
            .collect();
        html.push_str(r#"<link rel="icon" href="/64.png" sizes="64x64">"#);
        let urls = found(&html);
        assert_eq!(urls.len(), MAX_CANDIDATES);
        assert_eq!(urls[3], "https://www.example.com/64.png");
    }

    #[test]
    fn honors_a_base_href_and_drops_non_http_schemes() {
        let html = r#"<base href="https://cdn.example.net/assets/">
            <link rel="icon" href="logo.png" sizes="64x64">
            <link rel="icon" href="data:image/png;base64,AAAA" sizes="128x128">
            <link rel="icon" href="javascript:alert(1)" sizes="256x256">"#;
        let urls = found(html);
        assert_eq!(urls[0], "https://cdn.example.net/assets/logo.png");
        assert!(urls.iter().all(|url| url.starts_with("http")));
        assert!(urls.contains(&"https://www.example.com/favicon.ico".to_owned()));
    }

    #[test]
    fn deduplicates_and_caps_the_candidates() {
        let mut html = String::new();
        for index in 0..10 {
            html.push_str(&format!(
                r#"<link rel="icon" href="/i{index}.png" sizes="{}x{}">"#,
                50 + index,
                50 + index
            ));
        }
        html.push_str(r#"<link rel="icon" href="/i9.png" sizes="59x59">"#);
        let urls = found(&html);
        assert_eq!(urls.len(), MAX_CANDIDATES);
        assert_eq!(urls[0], "https://www.example.com/i9.png");
        let unique: std::collections::HashSet<_> = urls.iter().collect();
        assert_eq!(unique.len(), urls.len());
    }

    #[test]
    fn reads_sizes_values() {
        assert_eq!(declared_size("16x16 32x32"), 32);
        assert_eq!(declared_size("any"), 0);
        assert_eq!(declared_size("180x120"), 120);
        assert_eq!(declared_size("axb"), 0);
    }
    #[test]
    fn ignores_icon_markup_in_script_and_style_text() {
        let page = Url::parse("https://brand.com/").expect("url");
        let html = br#"<script>const example = '<link rel="icon" href="/fake.png" sizes="512x512">';</script><style>/* <link rel="icon" href="/fake-style.png" sizes="512x512"> */</style><link rel="icon" href="/real.png" sizes="128x128">"#;
        let found = candidates(html, &page);
        assert_eq!(found[0].path(), "/real.png");
        assert!(found.iter().all(|url| !url.path().contains("fake")));
    }
}
