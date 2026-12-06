//! Attachments of a received message: what a reader lists, and the bytes of one part
//! cut out of the raw message.
//!
//! Metadata is read when the message is parsed. The bytes are only decoded on demand
//! ([`extract`]), from the raw message or from a provider that returned it.
//!
//! File names and types come from the sender, so they are cleaned before they are
//! stored or shown: no path separators, no control characters, bounded length.
use mail_parser::{MessageParser, MessagePart};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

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
        .map(|part| {
            let content_type = content_type_of(&part);
            AttachmentInfo {
                part: part.id(),
                file_name: file_name_of(&part, &content_type),
                content_type,
                size: size_of(&part),
                content_id: content_id_of(&part),
                inline: part.is_inline(),
            }
        })
        .collect()
}

/// The cleaned file name, with `.ics` ensured on a calendar invitation so that the system
/// opens it in a calendar.
fn file_name_of(part: &MessagePart<'_>, content_type: &str) -> String {
    attachment_file_name(part.attachment_name().unwrap_or_default(), content_type)
}

pub fn attachment_file_name(name: &str, content_type: &str) -> String {
    let name = clean_file_name(name);
    let is_calendar = content_type.eq_ignore_ascii_case("text/calendar")
        || content_type.eq_ignore_ascii_case("application/ics");
    if !is_calendar || name.to_ascii_lowercase().ends_with(".ics") {
        return name;
    }
    if name == FALLBACK_FILE_NAME {
        "invite.ics".to_owned()
    } else {
        let mut end = name.len().min(MAX_FILE_NAME_BYTES - ".ics".len());
        while !name.is_char_boundary(end) {
            end -= 1;
        }
        clean_file_name(&format!("{}.ics", &name[..end]))
    }
}

fn content_id_of(part: &MessagePart<'_>) -> Option<String> {
    part.content_id()
        .map(|id| id.trim().trim_matches(['<', '>']).to_owned())
        .filter(|id| !id.is_empty())
}

/// The `data:` URL of a part a draft body can show.
fn image_url_of(part: &MessagePart<'_>) -> Option<(String, usize)> {
    if part.decoded_len() > crate::rich_body::MAX_IMAGE_BYTES {
        return None;
    }
    let content_type = content_type_of(part);
    if !crate::rich_body::IMAGE_TYPES.contains(&content_type.as_str()) {
        return None;
    }
    let payload = part.decoded();
    if payload.is_empty() || payload.len() > crate::rich_body::MAX_IMAGE_BYTES {
        return None;
    }
    Some((
        format!("data:{content_type};base64,{}", super::base64(&payload)),
        payload.len(),
    ))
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
    let source = message
        .html_body()
        .find(|part| matches!(part.kind(), mail_parser::PartKind::Html))
        .and_then(|part| part.text());
    let images: HashMap<_, _> = message
        .attachments()
        .filter_map(|part| Some((content_id_of(&part)?, image_url_of(&part)?)))
        .collect();
    let images = Arc::new(images);
    let shown = Arc::new(Mutex::new((
        crate::rich_body::MAX_IMAGES_BYTES,
        HashSet::new(),
    )));
    let html = source.as_deref().and_then(|html| {
        let (images, shown) = (Arc::clone(&images), Arc::clone(&shown));
        crate::rich_body::imported_draft_html(html, move |id| {
            let (url, bytes) = images.get(id)?;
            let mut budget = shown.lock().unwrap_or_else(PoisonError::into_inner);
            budget.0 = budget.0.checked_sub(*bytes)?;
            budget.1.insert(id.to_owned());
            Some(url.clone())
        })
    });
    let shown = match html {
        Some(ref clean) => {
            let mut retained =
                std::mem::take(&mut shown.lock().unwrap_or_else(PoisonError::into_inner).1);
            retained.retain(|id| {
                images
                    .get(id)
                    .is_some_and(|(url, _)| clean.contains(&format!(" src=\"{url}\"")))
            });
            retained
        }
        None => HashSet::new(),
    };
    let mut files = Vec::new();
    for part in message.attachments() {
        if content_id_of(&part).is_some_and(|id| shown.contains(&id)) {
            continue;
        }
        let bytes = extract_part(&part, per_file.min(remaining))?;
        remaining -= bytes.len();
        files.push(crate::attachments::LoadedAttachment {
            file_name: clean_file_name(part.attachment_name().unwrap_or_default()),
            content_type: content_type_of(&part),
            bytes,
        });
    }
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
    fn an_embedded_image_survives_writing_and_reading_a_draft_back() {
        let from = crate::mime::Address {
            name: None,
            address: "a@example.test".to_owned(),
        };
        let image = format!("data:image/png;base64,{}", "aGVs".repeat(40));
        let html = format!(r#"<p>Chart</p><img src="{image}" alt="Chart">"#);
        let raw = crate::mime::compose_with_attachments(
            &crate::mime::Composition {
                from: &from,
                to: std::slice::from_ref(&from),
                cc: &[],
                bcc: &[],
                subject: "Image",
                text: "Chart",
                html: Some(&html),
                message_id: "m@example.test",
                in_reply_to: None,
                references: &[],
                date: 0,
            },
            &[crate::mime::ComposedAttachment {
                file_name: "notes.txt",
                content_type: "text/plain",
                bytes: b"notes",
            }],
        );
        let written = String::from_utf8(raw.clone()).expect("the fixture is valid");
        assert!(written.contains("multipart/related"));
        assert!(written.contains("Content-ID: <image1.m@example.test>"));

        let (parsed, body_html, files) = parse_draft(&raw).expect("the fixture is valid");

        assert_eq!(parsed.body.trim(), "Chart");
        assert!(body_html.expect("the fixture is valid").contains(&image));
        let names: Vec<&str> = files.iter().map(|file| file.file_name.as_str()).collect();
        assert_eq!(names, ["notes.txt"]);
    }

    #[test]
    fn repeated_inline_references_stop_at_the_decoded_budget() {
        let bytes = vec![0; crate::rich_body::MAX_IMAGE_BYTES];
        let encoded = super::super::base64(&bytes);
        let html = r#"<img src="cid:pixel">"#.repeat(8);
        let raw = format!(
            "Content-Type: multipart/related; boundary=B\r\n\r\n--B\r\nContent-Type: text/html\r\n\r\n{html}\r\n--B\r\nContent-Type: image/png\r\nContent-ID: <pixel>\r\nContent-Transfer-Encoding: base64\r\n\r\n{encoded}\r\n--B--\r\n"
        );
        let (_, html, _) = parse_draft(raw.as_bytes()).expect("valid message");
        let html = html.expect("images within budget are retained");
        assert_eq!(html.matches("data:image/png;").count(), 3);
    }

    #[test]
    fn a_non_image_cid_reference_does_not_consume_its_attachment() {
        let raw = concat!(
            "Content-Type: multipart/related; boundary=B\r\n\r\n",
            "--B\r\nContent-Type: text/html\r\n\r\n<p>See file</p><img src=\"cid:report\">\r\n",
            "--B\r\nContent-Type: application/pdf\r\nContent-ID: <report>\r\n",
            "Content-Disposition: attachment; filename=report.pdf\r\n\r\nfile\r\n",
            "--B--\r\n",
        );
        let (_, html, files) = parse_draft(raw.as_bytes()).expect("valid message");
        assert_eq!(html.as_deref().map(str::trim), Some("<p>See file</p>"));
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].file_name, "report.pdf");
    }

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
    fn a_calendar_attachment_keeps_its_extension_whatever_the_name_length() {
        let long = "a".repeat(MAX_FILE_NAME_BYTES);
        let raw = format!(
            "From: a@example.test\r\nMIME-Version: 1.0\r\nContent-Type: text/calendar; name=\"{long}\"\r\n\r\nBEGIN:VCALENDAR\r\n"
        );
        let parsed = crate::mime::parse(raw.as_bytes());
        let name = &parsed.attachments[0].file_name;

        assert!(name.ends_with(".ics"));
        assert!(name.len() <= MAX_FILE_NAME_BYTES);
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
