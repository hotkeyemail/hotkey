//! Derive inert mail HTML from the original, never from a cached sanitizer result.
use crate::{AccountId, Engine, Error, MessageId};
use std::collections::HashSet;

static RENDER_SLOTS: std::sync::OnceLock<std::sync::Arc<tokio::sync::Semaphore>> =
    std::sync::OnceLock::new();
const MAX_HTML_BYTES: usize = 4 * 1024 * 1024;

/// Formatting and HTTPS image/stylesheet references for the isolated desktop renderer.
/// This output requires a sandbox and a resource-policy CSP; it is never app DOM.
fn sanitize(html: &str) -> String {
    ammonia::Builder::default()
        .url_schemes(HashSet::from(["https"]))
        .url_relative(ammonia::UrlRelative::Deny)
        .clean_content_tags(HashSet::from(["script"]))
        .add_tags(["style", "link"])
        .add_generic_attributes(["style", "class"])
        .add_tag_attributes("link", ["href", "rel", "type", "media"])
        .attribute_filter(|element, attribute, value| match (element, attribute) {
            ("img", "src") | ("link", "href") if value.starts_with("https://") => {
                Some(value.into())
            }
            ("link", "rel") => Some("stylesheet".into()),
            (_, "src" | "href" | "background" | "srcset") => None,
            _ => Some(value.into()),
        })
        .clean(html)
        .to_string()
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
            Some(sanitize(&html))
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
<a href="javascript:alert(1)">Link</a><a href="https://tracker">Remote</a>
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
}
