//! Derive inert mail HTML from the original, never from a cached sanitizer result.
use crate::{AccountId, Engine, Error, MessageId};
use std::collections::{HashMap, HashSet};

pub(crate) fn draft_html(html: &str) -> Option<String> {
    const LIMIT: usize = 1024 * 1024;
    if html.len() > LIMIT {
        return None;
    }
    let clean = ammonia::Builder::default()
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
            "s",
            "strike",
            "del",
            "code",
            "br",
            "a",
        ]))
        .clean_content_tags(HashSet::from([
            "script", "style", "title", "template", "iframe",
        ]))
        .generic_attributes(HashSet::new())
        .tag_attributes(HashMap::from([
            ("ol", HashSet::from(["start"])),
            ("a", HashSet::from(["href"])),
        ]))
        .url_schemes(HashSet::from(["https", "http", "mailto"]))
        .url_relative(ammonia::UrlRelative::Deny)
        .link_rel(None)
        .clean(html)
        .to_string();
    (!clean.trim().is_empty() && clean.len() <= LIMIT).then_some(clean)
}

static RENDER_SLOTS: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> =
    std::sync::OnceLock::new();
const MAX_HTML_BYTES: usize = 4 * 1024 * 1024;
/// Embedded images become `data:` URLs inside the HTML, so they are bounded one by one
/// and together. SVG is excluded: it can carry markup.
const MAX_INLINE_IMAGE_BYTES: usize = 1024 * 1024;
const MAX_INLINE_TOTAL_BYTES: usize = 4 * 1024 * 1024;
const INLINE_IMAGE_TYPES: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

/// Formatting, HTTPS image/stylesheet references and web or mail links for the isolated
/// desktop renderer. This output requires a sandbox and a resource-policy CSP; it is never
/// app DOM. Links are only addresses: the renderer hands a clicked one to the app.
fn sanitize(html: &str) -> String {
    ammonia::Builder::default()
        .url_schemes(HashSet::from(["https", "http", "mailto", "cid"]))
        .url_relative(ammonia::UrlRelative::Deny)
        // A document title would otherwise surface as stray text above the message.
        .clean_content_tags(HashSet::from(["script", "title"]))
        .add_tags([
            "style", "link", "font", "tfoot", "section", "address", "main",
        ])
        // Layout attributes from the table-and-spacer era; mail clients all honor them,
        // and without them widths, padding, spacing and backgrounds collapse.
        .add_generic_attributes([
            "style",
            "class",
            "id",
            "width",
            "height",
            "align",
            "valign",
            "bgcolor",
            "border",
            "cellpadding",
            "cellspacing",
            "colspan",
            "rowspan",
            "dir",
            "lang",
        ])
        .add_tag_attributes("font", ["color", "face", "size"])
        .add_tag_attributes("link", ["href", "rel", "type", "media"])
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            ("img", "src") if value.starts_with("cid:") => Some(value.into()),
            ("img", "src") | ("link", "href") if value.starts_with("https://") => {
                Some(value.into())
            }
            ("a", "href") => Some(value.into()),
            ("link", "rel") => Some("stylesheet".into()),
            (_, "src" | "href" | "background" | "srcset") => None,
            _ => Some(value.into()),
        })
        .clean(html)
        .to_string()
}

/// Replaces `src="cid:…"` on sanitized images with the matching embedded image, and
/// drops the attribute when the message does not carry one, so nothing is requested.
fn inline_images(html: String, message: &mail_parser::Message<'_>) -> String {
    const MARKER: &str = "src=\"cid:";
    if !html.contains(MARKER) {
        return html;
    }
    let mut output = String::with_capacity(html.len());
    let mut rest = html.as_str();
    let mut total = 0;
    while let Some(start) = rest.find(MARKER) {
        output.push_str(&rest[..start]);
        let after = &rest[start + MARKER.len()..];
        let Some(end) = after.find('"') else {
            rest = "";
            break;
        };
        let id = after[..end].replace("&amp;", "&");
        if let Some(uri) = embedded_image(message, &id, &mut total) {
            output.push_str("src=\"");
            output.push_str(&uri);
            output.push('"');
        }
        rest = &after[end + 1..];
    }
    output.push_str(rest);
    output
}

fn embedded_image(
    message: &mail_parser::Message<'_>,
    id: &str,
    total: &mut usize,
) -> Option<String> {
    let part = message.attachments().find(|part| {
        part.content_id()
            .is_some_and(|candidate| candidate.trim().trim_matches(['<', '>']) == id)
    })?;
    let content_type = part.content_type()?;
    let media = format!(
        "{}/{}",
        content_type.ctype().to_ascii_lowercase(),
        content_type.subtype()?.to_ascii_lowercase()
    );
    let length = part.decoded_len();
    if !INLINE_IMAGE_TYPES.contains(&media.as_str())
        || length > MAX_INLINE_IMAGE_BYTES
        || total.saturating_add(length) > MAX_INLINE_TOTAL_BYTES
    {
        return None;
    }
    *total += length;
    Some(format!(
        "data:{media};base64,{}",
        crate::mime::base64(&part.decoded())
    ))
}

impl Engine {
    /// Sanitized HTML, derived on demand from stored raw MIME. No network access.
    /// Returns no HTML for plain mail, missing/damaged raw copies, or oversized HTML;
    /// callers retain the stored plain-text fallback.
    ///
    /// # Errors
    /// Returns account/storage errors or `SourceUnavailable` if rendering fails.
    pub async fn message_html(
        &self,
        account: AccountId,
        message: MessageId,
    ) -> Result<Option<String>, Error> {
        let slot = RENDER_SLOTS
            .get_or_init(|| std::sync::Arc::new(tokio::sync::Semaphore::new(2)))
            .clone()
            .acquire_owned()
            .await
            .map_err(|_| Error::SourceUnavailable)?;
        let raw = match self.raw_message(account, message).await {
            Ok(raw) => raw,
            Err(Error::RawCopyUnavailable) => return Ok(None),
            Err(error) => return Err(error),
        };
        tokio::task::spawn_blocking(move || {
            let _slot = slot;
            let parsed = mail_parser::MessageParser::default().parse(&raw)?;
            let html = parsed.body_html(0)?;
            // mail-parser synthesizes HTML for text messages; only render real HTML.
            if parsed.html_body().len() == 0 || html.len() > MAX_HTML_BYTES {
                return None;
            }
            Some(inline_images(sanitize(&html), &parsed))
        })
        .await
        .map_err(|_| Error::SourceUnavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_active_content_and_non_https_paths() {
        let cleaned = sanitize(
            r#"<script>alert(1)</script><style>p{background:url(https://tracker)}</style>
<iframe src="https://tracker"></iframe><form action="https://tracker"><input></form>
<img src="//tracker" srcset="https://tracker 2x" onerror="alert(1)" style="background:URL(https://tracker)" alt="Blocked image">
<a href="javascript:alert(1)">Link</a><a href="data:text/html,evil">Data</a><a href="file:///etc">File</a>
<link rel="stylesheet" href="http://tracker/mail.css"><img src="http://tracker/pixel.gif">
<svg><animate onbegin="alert(1)"/></svg><math><mi>x</mi></math><p>Readable</p>"#,
        );
        for forbidden in [
            "<script", "<iframe", "<form", "<input", "src=", "srcset=", "href=", "onerror", "<svg",
            "<math",
        ] {
            assert!(!cleaned.contains(forbidden), "{forbidden}: {cleaned}");
        }
        assert!(cleaned.contains("Readable"));
        assert!(cleaned.contains("Blocked image"));
    }
    #[test]
    fn preserves_email_formatting_and_https_resources() {
        let cleaned = sanitize(
            r#"<style>.message{color:red}</style>
<link rel="preload" href="https://example.test/mail.css">
<table class="message"><tr><td style="padding:20px"><img src="https://example.test/logo.png"></td></tr></table>"#,
        );
        assert!(cleaned.contains("<style>"));
        assert!(cleaned.contains("padding:20px"));
        assert!(cleaned.contains("https://example.test/logo.png"));
        assert!(cleaned.contains("rel=\"stylesheet\""));
        assert!(!cleaned.contains("preload"));
        assert_eq!(sanitize(&cleaned), cleaned);
    }

    #[test]
    fn keeps_the_layout_attributes_mail_tables_rely_on() {
        let cleaned = sanitize(
            r##"<title>Weekly digest</title><table width="600" bgcolor="#eee" cellpadding="0" cellspacing="0" border="0" align="center">
<tfoot><tr><td valign="top" height="20" colspan="2"><font color="#333" face="Arial" size="2">Note</font></td></tr></tfoot></table>"##,
        );
        for kept in [
            "width=\"600\"",
            "bgcolor=",
            "cellpadding=\"0\"",
            "cellspacing=\"0\"",
            "valign=",
            "<font",
            "<tfoot",
            "color=\"#333\"",
        ] {
            assert!(cleaned.contains(kept), "{kept}: {cleaned}");
        }
        assert!(!cleaned.contains("Weekly digest"), "{cleaned}");
    }

    #[test]
    fn keeps_web_and_mail_links_as_inert_addresses() {
        let cleaned = sanitize(
            r#"<a href="https://example.test/a?b=1&amp;c=2" target="_blank" onclick="evil()">Web</a>
<a href="http://example.test/">Plain</a><a href="mailto:a@example.test?subject=Hi">Mail</a>"#,
        );
        for kept in [
            r#"href="https://example.test/a?b=1&amp;c=2""#,
            r#"href="http://example.test/""#,
            r#"href="mailto:a@example.test?subject=Hi""#,
        ] {
            assert!(cleaned.contains(kept), "{kept}: {cleaned}");
        }
        assert!(!cleaned.contains("target="), "{cleaned}");
        assert!(!cleaned.contains("onclick"), "{cleaned}");
        assert_eq!(sanitize(&cleaned), cleaned);
    }

    #[test]
    fn reparsing_cannot_restore_unsafe_or_relative_urls() {
        for source in [
            r#"<IMG SRC=&#106;avascript:evil>"#,
            r#"<a href="/local">Local</a>"#,
            r#"<img src="data:image/svg+xml,evil">"#,
        ] {
            let once = sanitize(source);
            assert_eq!(sanitize(&once), once);
            assert!(!once.contains("src="));
            assert!(!once.contains("href="));
        }
    }

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G'];

    fn related(html: &str, image_type: &str) -> Vec<u8> {
        format!(
            "From: a@example.test\r\nContent-Type: multipart/related; boundary=B\r\n\r\n\
--B\r\nContent-Type: text/html\r\n\r\n{html}\r\n\
--B\r\nContent-Type: {image_type}\r\nContent-ID: <logo@example>\r\n\
Content-Transfer-Encoding: base64\r\n\r\niVBORw==\r\n--B--\r\n"
        )
        .into_bytes()
    }

    fn render(raw: &[u8]) -> String {
        let parsed = mail_parser::MessageParser::default()
            .parse(raw)
            .expect("parsed");
        let html = parsed.body_html(0).expect("html");
        inline_images(sanitize(&html), &parsed)
    }

    #[test]
    fn embedded_images_replace_cid_references() {
        let raw = related(r#"<img src="cid:logo@example" alt="Logo">"#, "image/png");
        let rendered = render(&raw);
        assert!(
            rendered.contains("src=\"data:image/png;base64,iVBORw==\""),
            "{rendered}"
        );
        assert_eq!(crate::mime::base64(PNG), "iVBORw==");
    }

    #[test]
    fn unknown_or_unsafe_embedded_images_request_nothing() {
        for (html, image_type) in [
            (r#"<img src="cid:missing" alt="x">"#, "image/png"),
            (r#"<img src="cid:logo@example" alt="x">"#, "image/svg+xml"),
            (r#"<img src="cid:logo@example" alt="x">"#, "text/html"),
        ] {
            let rendered = render(&related(html, image_type));
            assert!(
                !rendered.contains("cid:") && !rendered.contains("data:"),
                "{rendered}"
            );
        }
    }
}
