//! Attachments of a received message: what a reader lists, and the bytes of one part
//! cut out of the raw message.
//!
//! Metadata is read when the message is parsed. The bytes are only decoded on demand
//! ([`extract`]), from the raw message or from a provider that returned it.
//!
//! File names and types come from the sender, so they are cleaned before they are
//! stored or shown: no path separators, no control characters, bounded length.
use mail_parser::{MessageParser, MessagePart};

/// The longest attachment file name kept, in bytes.
pub const MAX_FILE_NAME_BYTES: usize = 200;
/// The file name used when a part has none or nothing usable is left of it.
pub const FALLBACK_FILE_NAME: &str = "attachment";
/// The type used when a part declares none.
pub const FALLBACK_CONTENT_TYPE: &str = "application/octet-stream";
const MAX_CONTENT_TYPE_BYTES: usize = 100;

/// One attachment of a message, as read from its structure. Names are sender
/// content: no `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct AttachmentInfo {
    /// The part's number within the message (document order), which finds it again
    /// in the raw message.
    pub part: u32,
    pub file_name: String,
    /// `type/subtype`, lower case.
    pub content_type: String,
    /// The decoded size in bytes.
    pub size: u64,
    /// The `Content-ID` without angle brackets, for images a message body shows.
    pub content_id: Option<String>,
    /// Rendered inside the message instead of offered as a download.
    pub inline: bool,
}

/// The attachments of `message`, in document order.
pub(super) fn attachments_of(message: &mail_parser::Message<'_>) -> Vec<AttachmentInfo> {
    message
        .attachments()
        .map(|part| AttachmentInfo {
            part: part.id(),
            file_name: clean_file_name(part.attachment_name().unwrap_or_default()),
            content_type: content_type_of(&part),
            size: size_of(&part),
            content_id: part
                .content_id()
                .map(|id| id.trim().trim_matches(['<', '>']).to_owned())
                .filter(|id| !id.is_empty()),
            inline: part.is_inline(),
        })
        .collect()
}

fn size_of(part: &MessagePart<'_>) -> u64 {
    let length = if part.is_message() {
        part.raw().len()
    } else {
        part.decoded_len()
    };
    u64::try_from(length).unwrap_or(u64::MAX)
}

fn content_type_of(part: &MessagePart<'_>) -> String {
    let Some(content_type) = part.content_type() else {
        return FALLBACK_CONTENT_TYPE.to_owned();
    };
    let main = content_type.ctype().trim();
    let Some(sub) = content_type.subtype().map(str::trim) else {
        return FALLBACK_CONTENT_TYPE.to_owned();
    };
    let candidate = format!("{main}/{sub}").to_ascii_lowercase();
    if candidate.len() <= MAX_CONTENT_TYPE_BYTES && is_media_type(&candidate) {
        candidate
    } else {
        FALLBACK_CONTENT_TYPE.to_owned()
    }
}

/// `type/subtype` made of the characters RFC 6838 allows, so it is safe in a header.
fn is_media_type(value: &str) -> bool {
    let Some((main, sub)) = value.split_once('/') else {
        return false;
    };
    let token = |text: &str| {
        !text.is_empty()
            && text
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&byte))
    };
    token(main) && token(sub)
}

/// A file name that is safe to show and to write into a header or a path: path
/// separators and control characters become underscores, leading dots (hidden
/// files, `..`) are dropped, and the length is bounded without splitting a
/// character.
#[must_use]
pub fn clean_file_name(name: &str) -> String {
    let replaced: String = name
        .chars()
        .map(|character| {
            if character.is_control() || matches!(character, '/' | '\\' | '"' | ':') {
                '_'
            } else {
                character
            }
        })
        .collect();
    let trimmed = replaced.trim().trim_start_matches('.').trim();
    let mut end = trimmed.len().min(MAX_FILE_NAME_BYTES);
    while !trimmed.is_char_boundary(end) {
        end -= 1;
    }
    let bounded = trimmed[..end].trim();
    if bounded.is_empty() {
        FALLBACK_FILE_NAME.to_owned()
    } else {
        bounded.to_owned()
    }
}

/// Cleans a type a caller supplies (a file the person attaches): the same rule as
/// for a received one.
#[must_use]
pub fn clean_content_type(value: &str) -> String {
    let candidate = value.trim().to_ascii_lowercase();
    if candidate.len() <= MAX_CONTENT_TYPE_BYTES && is_media_type(&candidate) {
        candidate
    } else {
        FALLBACK_CONTENT_TYPE.to_owned()
    }
}

/// The decoded bytes of part number `part` of `raw`, or `None` when the message has
/// no such attachment. At most `limit` bytes: a larger part is `None` too, so a
/// hostile message cannot make this allocate without bound.
#[must_use]
pub fn extract(raw: &[u8], part: u32, limit: usize) -> Option<Vec<u8>> {
    let message = MessageParser::default().parse(raw)?;
    let found = message
        .attachments()
        .find(|candidate| candidate.id() == part)?;
    extract_part(&found, limit)
}

fn extract_part(found: &MessagePart<'_>, limit: usize) -> Option<Vec<u8>> {
    if found.is_message() {
        return Some(found.raw())
            .filter(|bytes| bytes.len() <= limit)
            .map(<[u8]>::to_vec);
    }
    if found.decoded_len() > limit {
        return None;
    }
    let decoded = found.decoded();
    (decoded.len() <= limit).then(|| decoded.into_owned())
}

/// Parses a draft and decodes its attachments in the same MIME pass.
pub(crate) fn parse_draft(
    raw: &[u8],
) -> Option<(
    super::ParsedMessage,
    Option<String>,
    Vec<crate::attachments::LoadedAttachment>,
)> {
    let message = MessageParser::default().parse(raw)?;
    let per_file = usize::try_from(crate::MAX_DRAFT_ATTACHMENT_BYTES).ok()?;
    let mut remaining = crate::raw_mime::MAX_RAW_BYTES;
    let mut files = Vec::new();
    for part in message.attachments() {
        let bytes = extract_part(&part, per_file.min(remaining))?;
        remaining -= bytes.len();
        files.push(crate::attachments::LoadedAttachment {
            file_name: clean_file_name(part.attachment_name().unwrap_or_default()),
            content_type: content_type_of(&part),
            bytes,
        });
    }
    let html = message
        .html_body()
        .find(|part| matches!(part.kind(), mail_parser::PartKind::Html))
        .and_then(|part| part.text())
        .and_then(|html| crate::html::draft_html(&html));
    Some((super::parse::parse_message(&message), html, files))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITH_ATTACHMENT: &[u8] = b"From: a@example.test\r\n\
To: b@example.test\r\n\
Subject: Files\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"B\"\r\n\
\r\n\
--B\r\n\
Content-Type: text/plain\r\n\
\r\n\
See attached.\r\n\
--B\r\n\
Content-Type: application/pdf; name=\"../report.pdf\"\r\n\
Content-Disposition: attachment; filename=\"../report.pdf\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
SGVsbG8gd29ybGQ=\r\n\
--B--\r\n";

    #[test]
    fn a_received_attachment_has_a_clean_name_type_and_decoded_size() {
        let parsed = crate::mime::parse(WITH_ATTACHMENT);
        assert_eq!(parsed.attachments.len(), 1);
        let attachment = &parsed.attachments[0];
        assert_eq!(attachment.file_name, "_report.pdf");
        assert_eq!(attachment.content_type, "application/pdf");
        assert_eq!(attachment.size, 11);
        assert!(!attachment.inline);
    }

    #[test]
    fn one_part_can_be_cut_out_of_the_raw_message_within_a_limit() {
        let parsed = crate::mime::parse(WITH_ATTACHMENT);
        let part = parsed.attachments[0].part;
        assert_eq!(
            extract(WITH_ATTACHMENT, part, 1024).as_deref(),
            Some(&b"Hello world"[..])
        );
        assert_eq!(extract(WITH_ATTACHMENT, part, 5), None, "over the limit");
        assert_eq!(
            extract(WITH_ATTACHMENT, part + 99, 1024),
            None,
            "no such part"
        );
    }

    #[test]
    fn file_names_cannot_escape_a_directory_or_break_a_header() {
        assert_eq!(clean_file_name("../../etc/passwd"), "_.._etc_passwd");
        assert_eq!(clean_file_name("a\r\nBcc: x@y.z"), "a__Bcc_ x@y.z");
        assert_eq!(clean_file_name("   "), FALLBACK_FILE_NAME);
        assert_eq!(clean_file_name(".hidden"), "hidden");
        let long = "\u{e9}".repeat(300);
        let cleaned = clean_file_name(&long);
        assert!(cleaned.len() <= MAX_FILE_NAME_BYTES);
        assert!(cleaned.chars().all(|character| character == '\u{e9}'));
    }

    #[test]
    fn a_declared_type_that_is_not_a_media_type_falls_back() {
        assert_eq!(clean_content_type("Image/PNG"), "image/png");
        assert_eq!(
            clean_content_type("text/plain\r\nBcc: x"),
            FALLBACK_CONTENT_TYPE
        );
        assert_eq!(clean_content_type("nonsense"), FALLBACK_CONTENT_TYPE);
    }
}
