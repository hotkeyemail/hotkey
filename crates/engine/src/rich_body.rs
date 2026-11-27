//! The formatted body the person writes: what a draft may hold, how it is sent and how
//! one edited in another client is read back.
//!
//! Embedded images live in the draft as `data:` URLs, so a save, a restart, provider
//! sync and Undo Send carry them without a second store. They become related MIME
//! parts only when a message is written. Images on the web stay addresses: nothing
//! here or in the composer requests them.
use ammonia::Builder;
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

/// The longest markup a draft may hold, not counting embedded images.
pub(crate) const MAX_MARKUP_BYTES: usize = 1024 * 1024;
/// The largest embedded image, decoded.
pub(crate) const MAX_IMAGE_BYTES: usize = 1024 * 1024;
/// The most embedded image data in one draft, decoded.
pub(crate) const MAX_IMAGES_BYTES: usize = 3 * 1024 * 1024;
const MAX_IMAGE_TAGS: usize = MAX_MARKUP_BYTES / "<img src=\"\">".len();
const IMAGE_URL_OVERHEAD: usize = "data:image/jpeg;base64,".len() + 4;
const MAX_HTML_BYTES: usize =
    MAX_MARKUP_BYTES + MAX_IMAGES_BYTES.div_ceil(3) * 4 + MAX_IMAGE_TAGS * IMAGE_URL_OVERHEAD;
const MAX_SPAN: u16 = 100;
pub(crate) const IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

const CELL_STYLE: &str = "border:1px solid #d4d4d4;padding:6px 10px;vertical-align:top";

/// An embedded image lifted out of the markup into its own MIME part.
pub(crate) struct RelatedImage {
    pub content_id: String,
    pub content_type: &'static str,
    /// Standard base64 without line breaks.
    pub base64: String,
}

/// The media type and base64 payload of a `data:` URL holding an allowed image.
fn embedded_image(url: &str) -> Option<(&'static str, &str)> {
    let (media, payload) = url.strip_prefix("data:")?.split_once(";base64,")?;
    let media = IMAGE_TYPES.into_iter().find(|allowed| *allowed == media)?;
    let data = payload.trim_end_matches('=');
    let padding = payload.len() - data.len();
    let clean = !data.is_empty()
        && data.len() % 4 != 1
        && (padding == 0 || (padding <= 2 && payload.len().is_multiple_of(4)))
        && data
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/'));
    clean.then_some((media, payload))
}

fn decoded_len(payload: &str) -> usize {
    payload.trim_end_matches('=').len() * 3 / 4
}

/// Whether the draft's markup and embedded images are within their separate limits.
pub(crate) fn within_limits(html: &str) -> bool {
    if html.len() > MAX_HTML_BYTES {
        return false;
    }
    let mut markup = html.len();
    let mut images = 0_usize;
    let mut rest = html;
    while let Some(start) = rest.find("data:image/") {
        let from = &rest[start..];
        let end = from.find(['"', '\'']).unwrap_or(from.len());
        if let Some((_, payload)) = embedded_image(&from[..end]) {
            let size = decoded_len(payload);
            if size > MAX_IMAGE_BYTES {
                return false;
            }
            images = images.saturating_add(size);
            markup = markup.saturating_sub(end);
        }
        rest = &from[end..];
    }
    markup <= MAX_MARKUP_BYTES && images <= MAX_IMAGES_BYTES
}

fn is_color(value: &str) -> bool {
    if let Some(hex) = value.strip_prefix('#') {
        return matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit());
    }
    let Some(channels) = value
        .strip_prefix("rgb(")
        .and_then(|rest| rest.strip_suffix(')'))
    else {
        return false;
    };
    let mut count = 0;
    let numeric = channels.split(',').all(|channel| {
        count += 1;
        channel.trim().parse::<u8>().is_ok()
    });
    numeric && count == 3
}

/// Keeps only the declarations the composer writes for this element.
fn safe_style(element: &str, value: &str) -> Option<String> {
    let kept: Vec<String> = value
        .split(';')
        .filter_map(|declaration| {
            let (property, value) = declaration.split_once(':')?;
            let property = property.trim().to_ascii_lowercase();
            let value = value.trim().to_ascii_lowercase();
            let allowed = match property.as_str() {
                "color" | "background-color" => element == "span" && is_color(&value),
                "text-align" => {
                    element != "span"
                        && matches!(value.as_str(), "left" | "center" | "right" | "justify")
                }
                _ => false,
            };
            allowed.then(|| format!("{property}: {value}"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join("; "))
}

fn draft_attribute<'value>(
    element: &str,
    attribute: &str,
    value: &'value str,
) -> Option<Cow<'value, str>> {
    match (element, attribute) {
        (_, "style") => safe_style(element, value).map(Cow::Owned),
        ("img", "src") => {
            (value.starts_with("https://") || embedded_image(value).is_some()).then(|| value.into())
        }
        ("a", "href") => {
            let url = value.trim_matches(|character: char| character <= ' ');
            let (scheme, _) = url.split_once(':')?;
            ["https", "http", "mailto"]
                .iter()
                .any(|allowed| scheme.eq_ignore_ascii_case(allowed))
                .then(|| url.into())
        }
        ("td" | "th", "colspan" | "rowspan") => value
            .parse::<u16>()
            .ok()
            .filter(|span| (1..=MAX_SPAN).contains(span))
            .map(|_| value.into()),
        _ => Some(value.into()),
    }
}

fn draft_builder<'rules>() -> Builder<'rules> {
    let mut builder = Builder::default();
    builder
        .tags(HashSet::from([
            "p",
            "div",
            "h1",
            "h2",
            "h3",
            "ul",
            "ol",
            "li",
            "blockquote",
            "strong",
            "b",
            "em",
            "i",
            "u",
            "s",
            "strike",
            "del",
            "code",
            "pre",
            "br",
            "hr",
            "a",
            "span",
            "img",
            "table",
            "thead",
            "tbody",
            "tr",
            "th",
            "td",
        ]))
        .clean_content_tags(HashSet::from([
            "script", "style", "title", "template", "iframe",
        ]))
        .generic_attributes(HashSet::new())
        .tag_attributes(HashMap::from([
            ("ol", HashSet::from(["start"])),
            ("a", HashSet::from(["href"])),
            ("img", HashSet::from(["src", "alt"])),
            ("span", HashSet::from(["style"])),
            ("p", HashSet::from(["style"])),
            ("h1", HashSet::from(["style"])),
            ("h2", HashSet::from(["style"])),
            ("h3", HashSet::from(["style"])),
            ("th", HashSet::from(["colspan", "rowspan"])),
            ("td", HashSet::from(["colspan", "rowspan"])),
        ]))
        .url_schemes(HashSet::from(["https", "http", "mailto", "data"]))
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None);
    builder
}

/// The markup a draft keeps: the composer's own formatting and nothing active.
pub(crate) fn draft_html(html: &str) -> Result<Option<String>, crate::Error> {
    if html.len() > MAX_HTML_BYTES {
        return Err(crate::Error::MessageTooLarge);
    }
    let clean = draft_builder()
        .attribute_filter(draft_attribute)
        .clean(html)
        .to_string();
    let clean = without_empty_images(&clean);
    if !within_limits(&clean) {
        return Err(crate::Error::MessageTooLarge);
    }
    Ok((!clean.trim().is_empty()).then_some(clean))
}

/// Removes images whose source was refused. Reads serialized markup, where every
/// attribute value is quoted and holds no bare quote.
fn without_empty_images(html: &str) -> String {
    let mut output = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<img") {
        let mut quoted = false;
        let Some(end) = rest[start..].bytes().position(|byte| {
            quoted ^= byte == b'"';
            byte == b'>' && !quoted
        }) else {
            break;
        };
        let (before, from) = rest.split_at(start);
        let (tag, after) = from.split_at(end + 1);
        output.push_str(before);
        if tag.contains(" src=\"") {
            output.push_str(tag);
        }
        rest = after;
    }
    output.push_str(rest);
    output
}

/// Pins the lifetimes a closure needs to serve as an attribute filter.
fn attribute_rules<Rules>(rules: Rules) -> Rules
where
    Rules: for<'value> Fn(&str, &str, &'value str) -> Option<Cow<'value, str>>,
{
    rules
}

/// Reads a draft body written elsewhere. `resolve` turns a `Content-ID` into the
/// `data:` URL of an image the message carries. Web images are dropped: another
/// client may have quoted a tracker into the draft.
pub(crate) fn imported_draft_html(
    html: &str,
    resolve: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
) -> Option<String> {
    if html.len() > MAX_HTML_BYTES {
        return None;
    }
    let mut builder = draft_builder();
    builder
        .add_url_schemes(["cid"])
        .attribute_filter(attribute_rules(
            move |element, attribute, value| match value.strip_prefix("cid:") {
                Some(id) if element == "img" && attribute == "src" => resolve(id).map(Cow::Owned),
                Some(_) => None,
                None if element == "img" && value.starts_with("https://") => None,
                None => draft_attribute(element, attribute, value),
            },
        ));
    let resolved = builder.clean(html).to_string();
    draft_html(&resolved).ok().flatten()
}

/// The markup as a message carries it: images become related parts, and tables and
/// code gain the inline styles a recipient's mail app needs to show them.
pub(crate) fn mail_html(html: &str, content_id_seed: &str) -> (String, Vec<RelatedImage>) {
    let images = Arc::new(Mutex::new(Vec::<RelatedImage>::new()));
    let lifted = Arc::clone(&images);
    let seed = content_id_seed.to_owned();
    let lift = attribute_rules(move |element, attribute, value| {
        if element == "img"
            && attribute == "src"
            && let Some((content_type, payload)) = embedded_image(value)
        {
            let mut images = lifted.lock().unwrap_or_else(PoisonError::into_inner);
            let content_id = format!("image{}.{seed}", images.len() + 1);
            let source = format!("cid:{content_id}");
            images.push(RelatedImage {
                content_id,
                content_type,
                base64: payload.to_owned(),
            });
            return Some(Cow::Owned(source));
        }
        let fixed = matches!(element, "table" | "th" | "td" | "img" | "pre");
        if fixed && attribute == "style" {
            return Some(value.into());
        }
        draft_attribute(element, attribute, value)
    });
    let mut builder = draft_builder();
    builder
        .add_url_schemes(["cid"])
        .set_tag_attribute_value("table", "style", "border-collapse:collapse")
        .set_tag_attribute_value("th", "style", CELL_STYLE)
        .set_tag_attribute_value("td", "style", CELL_STYLE)
        .set_tag_attribute_value("img", "style", "max-width:100%;height:auto")
        .set_tag_attribute_value(
            "pre",
            "style",
            "background:#f4f4f5;padding:10px 12px;white-space:pre-wrap",
        )
        .attribute_filter(lift);
    let markup = builder.clean(html).to_string();
    let images = std::mem::take(&mut *images.lock().unwrap_or_else(PoisonError::into_inner));
    (markup, images)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIXEL: &str = "data:image/png;base64,aGVsbG8=";

    #[test]
    fn keeps_composer_formatting_and_drops_every_other_declaration() {
        let clean = draft_html(
            r##"<p style="text-align: center; position: fixed"><u>Hi</u> <span style="color: #dc2626; background-color: rgb(254, 226, 226); background-image: url(https://tracker.test)">there</span></p><pre><code>x</code></pre><hr>"##,
        )
        .expect("the fixture is valid")
        .expect("the fixture retains markup");
        assert!(clean.contains(r#"<p style="text-align: center">"#));
        assert!(clean.contains(r#"style="color: #dc2626; background-color: rgb(254, 226, 226)""#));
        assert!(clean.contains("<u>Hi</u>"));
        assert!(clean.contains("<pre><code>x</code></pre><hr>"));
        assert!(!clean.contains("tracker"));
        assert!(!clean.contains("position"));
    }

    #[test]
    fn rejects_markup_that_expands_past_the_draft_limit() {
        let text = "x".repeat(MAX_MARKUP_BYTES - "<p><strong>&</strong></p>".len());
        let html = format!("<p><strong>{text}&</strong></p>");
        assert!(within_limits(&html));
        assert!(matches!(
            draft_html(&html),
            Err(crate::Error::MessageTooLarge)
        ));
    }

    #[test]
    fn the_raw_cap_includes_each_image_prefix_and_base64_padding() {
        let payload = format!("{}==", "A".repeat(MAX_IMAGE_BYTES.div_ceil(3) * 4 - 2));
        let image = format!(r#"<img src="data:image/png;base64,{payload}">"#);
        let body = format!(
            "{}{}",
            "x".repeat(MAX_MARKUP_BYTES - 3 * r#"<img src="">"#.len()),
            image.repeat(3)
        );
        assert!(within_limits(&body));
    }

    #[test]
    fn anchor_schemes_are_checked_case_insensitively_and_separately_from_images() {
        let clean = draft_html(
            r#"<a href="DATA:text/plain,hello">Bad</a><a href="HTTPS://example.test/">Safe</a>"#,
        )
        .expect("within budget")
        .expect("contains links");
        assert!(clean.contains("<a>Bad</a>"));
        assert!(clean.contains(r#"<a href="HTTPS://example.test/">Safe</a>"#));
    }

    #[test]
    fn rejects_colors_that_are_not_plain_values() {
        for value in [
            "url(https://tracker.test)",
            "var(--x)",
            "#12",
            "rgb(1,2)",
            "rgb(1,2,999)",
        ] {
            assert!(!is_color(value), "{value}");
        }
    }

    #[test]
    fn keeps_tables_with_bounded_spans() {
        let clean = draft_html(
            r#"<table onclick="x()"><colgroup><col></colgroup><tbody><tr><th colspan="2" rowspan="9999">A</th></tr></tbody></table>"#,
        )
        .expect("the fixture is valid")
        .expect("the fixture retains markup");
        assert_eq!(
            clean,
            r#"<table><tbody><tr><th colspan="2">A</th></tr></tbody></table>"#
        );
    }

    #[test]
    fn keeps_raster_and_https_images_and_no_other_source() {
        let clean = draft_html(&format!(
            r#"<img src="{PIXEL}" alt="a"><img src="https://example.test/a.png"><img src="http://example.test/b.png"><img src="data:image/svg+xml;base64,aGVsbG8="><a href="{PIXEL}">x</a>"#
        ))
        .expect("the fixture is valid")
        .expect("the fixture retains markup");
        assert!(clean.contains(PIXEL));
        assert!(clean.contains("https://example.test/a.png"));
        assert!(!clean.contains("http://example.test"));
        assert!(!clean.contains("svg"));
        assert!(!clean.contains("href"));
    }

    #[test]
    fn limits_images_separately_from_markup() {
        let image = |bytes: usize| {
            format!(
                r#"<img src="data:image/png;base64,{}">"#,
                "A".repeat(bytes.div_ceil(3) * 4)
            )
        };
        assert!(within_limits(&image(900_000).repeat(3)));
        assert!(!within_limits(&image(MAX_IMAGE_BYTES + 4)));
        assert!(!within_limits(&image(900_000).repeat(4)));
        assert!(!within_limits(&"a".repeat(MAX_MARKUP_BYTES + 1)));
    }

    #[test]
    fn sending_lifts_images_into_parts_and_styles_tables() {
        let (markup, images) = mail_html(
            &format!(
                r#"<table><tbody><tr><td><img src="{PIXEL}" alt="<td>"></td></tr></tbody></table>"#
            ),
            "seed@hotkey",
        );
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].content_type, "image/png");
        assert_eq!(images[0].base64, "aGVsbG8=");
        assert!(markup.contains(r#"src="cid:image1.seed@hotkey""#));
        assert!(markup.contains("border-collapse:collapse"));
        assert!(markup.contains(CELL_STYLE));
        assert!(!markup.contains("data:"));
        let (unstyled, _) = mail_html(
            r#"<table style="position:fixed"><tbody><tr><td style="color:red">x</td></tr></tbody></table>"#,
            "seed@hotkey",
        );
        assert!(!unstyled.contains("position"));
        assert!(!unstyled.contains("color:red"));
    }

    #[test]
    fn importing_restores_carried_images_and_drops_unknown_ones() {
        let clean = imported_draft_html(
            r#"<p><img src="cid:known" alt="a"><img src="cid:missing"></p>"#,
            |id| (id == "known").then(|| PIXEL.to_owned()),
        )
        .expect("the fixture is valid");
        assert!(clean.contains(PIXEL));
        assert!(!clean.contains("cid:"));
    }
}
