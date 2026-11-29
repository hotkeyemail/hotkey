//! Reading raw RFC 5322 / MIME messages, which every provider can deliver (Gmail
//! as `format=RAW`, IMAP as the message body). Parsing never fails: malformed
//! input yields whatever fields could be read, and empty values otherwise.
//!
//! Parsed values are message content. Never log them.
use std::collections::HashSet;

use mail_parser::{AddressList, MessageParser, TextList};

use super::address::{Address, is_valid_address};
use super::compose::is_valid_message_id;

/// What the engine keeps from a raw message today. Plain text only.
///
/// Every address and message identifier here is safe to write back into a header
/// when replying: entries that are malformed or could break a header are dropped.
#[derive(Clone, PartialEq, Eq)]
pub struct ParsedMessage {
    /// The first `From` mailbox. Unlike the address lists below, the address is kept
    /// as written even when it is not valid, because it is only shown; it is empty
    /// when the message has no `From`.
    pub sender: Address,
    pub subject: String,
    /// The text body, converted from HTML when the message has no text part.
    pub body: String,
    /// The `Date` header, in milliseconds since the Unix epoch.
    pub sent_at: Option<i64>,
    /// The `Message-ID` header without angle brackets.
    pub message_id: Option<String>,
    /// Where replies go: the `Reply-To` addresses, else the `From` addresses.
    pub reply_to: Vec<Address>,
    /// The `To` then `Cc` addresses, each address once (compared ignoring case),
    /// for "reply all".
    pub recipients: Vec<Address>,
    /// The `To`, `Cc` and `Bcc` lists on their own, for reading a draft back.
    pub to: Vec<Address>,
    pub cc: Vec<Address>,
    pub bcc: Vec<Address>,
    /// The thread's earlier message identifiers, oldest first and without angle
    /// brackets: the `References` header, then any `In-Reply-To` identifier it
    /// does not already contain (older mail sometimes sends only `In-Reply-To`).
    pub references: Vec<String>,
    /// The attachments, in document order. Metadata only: the bytes are cut out of
    /// the raw message when wanted ([`super::extract_attachment`]).
    pub attachments: Vec<super::AttachmentInfo>,
    /// How the message offers to end a subscription (`List-Unsubscribe`).
    pub unsubscribe: Option<super::Unsubscribe>,
    /// The event of a calendar invitation the message carries.
    pub invite: Option<super::CalendarInvite>,
}

impl ParsedMessage {
    fn empty() -> Self {
        Self {
            sender: Address {
                name: None,
                address: String::new(),
            },
            subject: String::new(),
            body: String::new(),
            sent_at: None,
            message_id: None,
            reply_to: Vec::new(),
            recipients: Vec::new(),
            to: Vec::new(),
            cc: Vec::new(),
            bcc: Vec::new(),
            references: Vec::new(),
            attachments: Vec::new(),
            unsubscribe: None,
            invite: None,
        }
    }
}

/// Parses `raw`. Unreadable parts become empty strings, empty lists or `None`.
pub fn parse(raw: &[u8]) -> ParsedMessage {
    let Some(message) = MessageParser::default().parse(raw) else {
        return ParsedMessage::empty();
    };
    parse_message(&message)
}

pub(super) fn parse_message(message: &mail_parser::Message<'_>) -> ParsedMessage {
    let from = message.from();
    let reply_to = match message.reply_to() {
        Some(reply_to) if has_valid_mailbox(&reply_to) => vec![reply_to],
        _ => from.into_iter().collect(),
    };
    let recipients: Vec<AddressList<'_>> = message.to().into_iter().chain(message.cc()).collect();
    let in_reply_to = message.in_reply_to();
    let thread_identifiers: Vec<TextList<'_>> = message
        .references()
        .into_iter()
        .chain(in_reply_to)
        .collect();
    ParsedMessage {
        sender: from
            .map(|from| sender_mailbox(&from))
            .unwrap_or_else(|| ParsedMessage::empty().sender),
        subject: message.subject().unwrap_or_default().to_owned(),
        body: message
            .body_text(0)
            .map(|text| text.into_owned())
            .unwrap_or_default(),
        sent_at: message
            .date()
            .and_then(|date| date.to_timestamp().checked_mul(1000)),
        message_id: message.message_id().map(str::to_owned),
        reply_to: unique_addresses(&reply_to),
        recipients: unique_addresses(&recipients),
        to: unique_addresses(&message.to().into_iter().collect::<Vec<_>>()),
        cc: unique_addresses(&message.cc().into_iter().collect::<Vec<_>>()),
        bcc: unique_addresses(&message.bcc().into_iter().collect::<Vec<_>>()),
        references: unique_identifiers(&thread_identifiers),
        attachments: super::attachments::attachments_of(message),
        unsubscribe: unsubscribe_of(message),
        invite: super::invite::invite_of(message),
    }
}

fn unsubscribe_of(message: &mail_parser::Message<'_>) -> Option<super::Unsubscribe> {
    let headers = message.headers();
    let list = headers.get(mail_parser::HeaderName::ListUnsubscribe)?;
    let post = headers.get(mail_parser::HeaderName::ListUnsubscribePost);
    super::unsubscribe::from_headers(
        list.raw_value(),
        post.as_ref().map(|header| header.raw_value()),
    )
}

/// Whether the list has at least one address worth replying to, so that an
/// unusable `Reply-To` falls back to `From` instead of leaving no one to reply to.
fn has_valid_mailbox(list: &AddressList<'_>) -> bool {
    list.mailboxes()
        .filter_map(|mailbox| mailbox.address())
        .any(|address| is_valid_address(address.trim()))
}

/// Every valid mailbox of `lists` in order (groups flattened), keeping the first
/// of any addresses that differ only in case.
fn unique_addresses(lists: &[AddressList<'_>]) -> Vec<Address> {
    let mut seen = HashSet::new();
    let mut addresses = Vec::new();
    for mailbox in lists.iter().flat_map(AddressList::mailboxes) {
        let Some(address) = mailbox.address().map(str::trim) else {
            continue;
        };
        if !is_valid_address(address) || !seen.insert(address.to_lowercase()) {
            continue;
        }
        let name = mailbox
            .name()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        addresses.push(Address {
            name,
            address: address.to_owned(),
        });
    }
    addresses
}

/// Every valid identifier of `lists` in order, each once. Identifiers are
/// case-sensitive, so they are compared exactly.
fn unique_identifiers(lists: &[TextList<'_>]) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut identifiers = Vec::new();
    for identifier in lists.iter().flat_map(TextList::iter) {
        if is_valid_message_id(identifier) && seen.insert(identifier) {
            identifiers.push(identifier.to_owned());
        }
    }
    identifiers
}

fn sender_mailbox(from: &AddressList<'_>) -> Address {
    let Some(first) = from.first() else {
        return ParsedMessage::empty().sender;
    };
    let name = first
        .name()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let address = first
        .address()
        .map(str::trim)
        .unwrap_or_default()
        .to_owned();
    Address { name, address }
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
        assert_eq!(parsed.sender, named("Ana Silva", "ana@example.test"));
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
        assert_eq!(parsed.sender, bare("ben@example.test"));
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
            assert!(parsed.reply_to.is_empty());
            assert!(parsed.recipients.is_empty());
            assert!(parsed.references.is_empty());
        }
    }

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
    fn replies_go_to_reply_to_when_present() {
        let raw = b"From: Ana Silva <ana@example.test>\r\n\
Reply-To: Team <team@example.test>, ana@example.test\r\n\
\r\n\
Body\r\n";
        assert_eq!(
            parse(raw).reply_to,
            [named("Team", "team@example.test"), bare("ana@example.test")]
        );
    }

    #[test]
    fn replies_go_to_from_without_a_usable_reply_to() {
        for reply_to in [&b""[..], b"Reply-To: not an address\r\n"] {
            let mut raw = b"From: Ana Silva <ana@example.test>\r\n".to_vec();
            raw.extend_from_slice(reply_to);
            raw.extend_from_slice(b"\r\nBody\r\n");
            assert_eq!(
                parse(&raw).reply_to,
                [named("Ana Silva", "ana@example.test")]
            );
        }
    }

    #[test]
    fn recipients_are_to_then_cc_without_case_insensitive_duplicates() {
        let raw = b"From: ana@example.test\r\n\
To: Ben <ben@example.test>, team: cy@example.test, Ana@Example.test;\r\n\
Cc: BEN@EXAMPLE.TEST, \"Dee, D.\" <dee@example.test>, not-an-address\r\n\
\r\n\
Body\r\n";
        assert_eq!(
            parse(raw).recipients,
            [
                named("Ben", "ben@example.test"),
                bare("cy@example.test"),
                bare("Ana@Example.test"),
                named("Dee, D.", "dee@example.test"),
            ]
        );
    }

    #[test]
    fn references_come_before_in_reply_to_identifiers_they_lack() {
        let raw = b"From: ana@example.test\r\n\
References: <root@example.test>\r\n <middle@example.test> <root@example.test>\r\n\
In-Reply-To: <middle@example.test> <parent@example.test>\r\n\
\r\n\
Body\r\n";
        assert_eq!(
            parse(raw).references,
            [
                "root@example.test",
                "middle@example.test",
                "parent@example.test"
            ]
        );
    }

    #[test]
    fn in_reply_to_alone_is_the_thread() {
        let raw = b"From: ana@example.test\r\n\
In-Reply-To: <parent@example.test>\r\n\
\r\n\
Body\r\n";
        assert_eq!(parse(raw).references, ["parent@example.test"]);
    }

    #[test]
    fn malformed_thread_and_address_headers_yield_empty_lists() {
        let raw = b"From: <<>>\r\n\
To: ,,,\r\n\
References: \x00\xff garbage <\r\n\
In-Reply-To: <>\r\n\
\r\n\
Body\r\n";
        let parsed = parse(raw);
        assert!(parsed.reply_to.is_empty());
        assert!(parsed.recipients.is_empty());
        assert!(
            parsed
                .references
                .iter()
                .all(|identifier| is_valid_message_id(identifier)),
            "only header-safe identifiers are kept"
        );
    }
}
