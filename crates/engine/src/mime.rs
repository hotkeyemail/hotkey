//! Reading raw RFC 5322 / MIME messages, which every provider can deliver (Gmail
//! as `format=RAW`, IMAP as the message body). Parsing never fails: malformed
//! input yields whatever fields could be read, and empty text otherwise.
//!
//! Parsed values are message content. Never log them.
use mail_parser::{AddressList, MessageParser};

/// What the engine keeps from a raw message today. Plain text only.
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedMessage {
    /// The sender's display name, else their address, else empty.
    pub sender: String,
    pub subject: String,
    /// The text body, converted from HTML when the message has no text part.
    pub body: String,
    /// The `Date` header, in milliseconds since the Unix epoch.
    pub sent_at: Option<i64>,
    /// The `Message-ID` header without angle brackets.
    pub message_id: Option<String>,
}

/// Parses `raw`. Unreadable parts become empty strings or `None`.
pub fn parse(raw: &[u8]) -> ParsedMessage {
    let Some(message) = MessageParser::default().parse(raw) else {
        return ParsedMessage {
            sender: String::new(),
            subject: String::new(),
            body: String::new(),
            sent_at: None,
            message_id: None,
        };
    };
    ParsedMessage {
        sender: message
            .from()
            .map(|from| sender_name(&from))
            .unwrap_or_default(),
        subject: message.subject().unwrap_or_default().to_owned(),
        body: message
            .body_text(0)
            .map(|text| text.into_owned())
            .unwrap_or_default(),
        sent_at: message
            .date()
            .and_then(|date| date.to_timestamp().checked_mul(1000)),
        message_id: message.message_id().map(str::to_owned),
    }
}

fn sender_name(from: &AddressList<'_>) -> String {
    let Some(first) = from.first() else {
        return String::new();
    };
    let name = first.name().map(str::trim).filter(|name| !name.is_empty());
    let address = first
        .address()
        .map(str::trim)
        .filter(|addr| !addr.is_empty());
    match (name, address) {
        (Some(name), Some(address)) if name != address => format!("{name} · {address}"),
        (Some(name), _) => name.to_owned(),
        (None, Some(address)) => address.to_owned(),
        (None, None) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_message_yields_its_headers_and_text() {
        let raw = b"From: Ana Silva <ana@example.test>\r\n\
To: you@example.test\r\n\
Subject: Plans for Thursday\r\n\
Date: Tue, 14 Nov 2023 22:13:20 +0000\r\n\
Message-ID: <plans-1@example.test>\r\n\
\r\n\
See you at ten.\r\n";
        let parsed = parse(raw);
        assert_eq!(parsed.sender, "Ana Silva · ana@example.test");
        assert_eq!(parsed.subject, "Plans for Thursday");
        assert_eq!(parsed.body.trim_end(), "See you at ten.");
        assert_eq!(parsed.sent_at, Some(1_700_000_000_000));
        assert_eq!(parsed.message_id.as_deref(), Some("plans-1@example.test"));
    }

    #[test]
    fn encoded_headers_and_an_address_without_a_name_are_readable() {
        let raw = b"From: ben@example.test\r\n\
Subject: =?UTF-8?B?Q2Fmw6kgbWHDsWFuYQ==?=\r\n\
\r\n\
Body\r\n";
        let parsed = parse(raw);
        assert_eq!(parsed.sender, "ben@example.test");
        assert_eq!(parsed.subject, "Caf\u{e9} ma\u{f1}ana");
    }

    #[test]
    fn the_text_part_of_an_alternative_message_is_preferred() {
        let raw = b"From: news@example.test\r\n\
Subject: Weekly\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/alternative; boundary=\"b1\"\r\n\
\r\n\
--b1\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
Plain version\r\n\
--b1\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>HTML version</p>\r\n\
--b1--\r\n";
        assert_eq!(parse(raw).body.trim_end(), "Plain version");
    }

    #[test]
    fn an_html_only_message_is_converted_to_text() {
        let raw = b"From: news@example.test\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>Hello <b>there</b></p><script>steal()</script>\r\n";
        let body = parse(raw).body;
        assert!(body.contains("Hello there"), "{body:?}");
        assert!(!body.contains('<'), "no markup survives: {body:?}");
    }

    #[test]
    fn legacy_japanese_charsets_are_decoded() {
        // "こんにちは" in ISO-2022-JP.
        let raw = b"From: tanaka@example.test\r\n\
Content-Type: text/plain; charset=ISO-2022-JP\r\n\
\r\n\
\x1b$B$3$s$K$A$O\x1b(B\r\n";
        assert_eq!(
            parse(raw).body.trim_end(),
            "\u{3053}\u{3093}\u{306b}\u{3061}\u{306f}"
        );
    }

    #[test]
    fn malformed_input_never_fails() {
        for raw in [&b""[..], b"\x00\xff\xfe garbage", b"Subject: only a header"] {
            let parsed = parse(raw);
            assert!(parsed.message_id.is_none());
            assert!(parsed.sent_at.is_none());
        }
    }
}
