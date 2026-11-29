//! Writing outgoing messages with UTF-8 body parts in quoted-printable and
//! RFC 2047 encoded words for non-ASCII headers. A formatted body uses
//! `multipart/alternative`. Attachments wrap the body in `multipart/mixed`.
//!
//! Composition cannot fail. Every value is cleaned on the way in instead, because a
//! line break copied from a subject, name, address or identifier into a header
//! would let its text add headers (more recipients, say): header injection.
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::address::{Address, is_forbidden_in_address};

/// RFC 5322's recommended header line length; longer lines are folded where
/// they have whitespace to fold at.
const MAX_HEADER_LINE: usize = 78;
/// RFC 2045's limit for a quoted-printable line, soft line break included.
const MAX_QUOTED_PRINTABLE_LINE: usize = 76;
/// RFC 2047's limit is 75 characters per encoded word. Words are kept shorter so
/// the first one still fits after `Subject: ` (the longest header name that holds
/// encoded words) on a [`MAX_HEADER_LINE`] line, instead of being folded onto a
/// line of its own: 78 - 9 = 69.
const MAX_ENCODED_WORD: usize = MAX_HEADER_LINE - "Subject: ".len();
const ENCODED_WORD_START: &str = "=?UTF-8?B?";
const ENCODED_WORD_END: &str = "?=";
/// Base64 turns every 3 bytes into 4 characters, so this many UTF-8 bytes keep an
/// encoded word within [`MAX_ENCODED_WORD`]: (69 - 12) / 4 * 3 = 42.
const MAX_ENCODED_WORD_BYTES: usize =
    (MAX_ENCODED_WORD - ENCODED_WORD_START.len() - ENCODED_WORD_END.len()) / 4 * 3;
/// A plain word longer than this could not fit on a folded header line, so text
/// holding one is written as encoded words, which can be split anywhere.
const MAX_PLAIN_WORD: usize = MAX_HEADER_LINE - 1;
const MAX_BASE64_LINE: usize = 76;
/// The `Message-ID` domain when the given one has no usable characters.
const FALLBACK_MESSAGE_ID_DOMAIN: &str = "localhost";

const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Everything needed to write one message. It borrows message
/// content, so it deliberately does not implement `Debug`.
///
/// Addresses are expected to come from [`super::parse_address_list`] or
/// [`super::parse`]; characters that could break a header are removed from any
/// other address, and an address left empty is skipped.
pub struct Composition<'a> {
    pub from: &'a Address,
    pub to: &'a [Address],
    pub cc: &'a [Address],
    /// Written as a `Bcc` header when non-empty. The raw message goes to providers
    /// that deliver from it (Gmail reads the blind recipients from this header and
    /// strips it before delivery). An adapter that delivers over SMTP must instead
    /// pass these recipients in the envelope and remove the header itself.
    pub bcc: &'a [Address],
    pub subject: &'a str,
    /// The body. Any line ending style is accepted; the output uses CRLF.
    pub text: &'a str,
    pub html: Option<&'a str>,
    /// Without angle brackets; see [`new_message_id`]. Omitted if it has no usable
    /// characters, so callers must not pass an empty one.
    pub message_id: &'a str,
    /// The replied-to message's identifier, without angle brackets.
    pub in_reply_to: Option<&'a str>,
    /// The thread's identifiers, without angle brackets, oldest first.
    pub references: &'a [String],
    /// Milliseconds since the Unix epoch, written in UTC.
    pub date: i64,
}

/// Writes `message` as an RFC 5322 message with CRLF line endings, ready to hand
/// to a provider.
///
/// `To`, `Cc` and `Bcc` are each omitted when empty (an address header must list
/// at least one address), as are `In-Reply-To` and `References` when absent.
#[must_use]
pub fn compose(message: &Composition<'_>) -> Vec<u8> {
    compose_with_attachments(message, &[])
}

/// A file to attach to an outgoing message.
#[derive(Clone, Copy)]
pub struct ComposedAttachment<'a> {
    /// Cleaned with [`super::clean_file_name`] by the caller; made safe for a header
    /// here too.
    pub file_name: &'a str,
    /// `type/subtype`, cleaned with [`super::clean_content_type`] by the caller.
    pub content_type: &'a str,
    pub bytes: &'a [u8],
}

/// Like [`compose`], with `attachments` after the body.
#[must_use]
pub fn compose_with_attachments(
    message: &Composition<'_>,
    attachments: &[ComposedAttachment<'_>],
) -> Vec<u8> {
    compose_parts(message, attachments, None)
}

/// Like [`compose`], with the text body and `calendar` (an iCalendar reply, RFC 6047) as
/// alternatives, so a calendar application answers it and a mail reader shows the text.
#[must_use]
pub fn compose_calendar_reply(message: &Composition<'_>, calendar: &str) -> Vec<u8> {
    compose_parts(message, &[], Some(calendar))
}

fn compose_parts(
    message: &Composition<'_>,
    attachments: &[ComposedAttachment<'_>],
    calendar: Option<&str>,
) -> Vec<u8> {
    let mut output = String::with_capacity(1024 + message.text.len() * 3 / 2);
    write_header(&mut output, "Date", &[format_date(message.date)]);
    write_header(
        &mut output,
        "From",
        &address_list_tokens(std::slice::from_ref(message.from)),
    );
    write_address_header_if_any(&mut output, "To", message.to);
    write_address_header_if_any(&mut output, "Cc", message.cc);
    write_address_header_if_any(&mut output, "Bcc", message.bcc);
    write_header(
        &mut output,
        "Subject",
        &unstructured_tokens(message.subject),
    );

    let message_id = clean_message_id(message.message_id);
    if !message_id.is_empty() {
        write_header(&mut output, "Message-ID", &[format!("<{message_id}>")]);
    }
    let in_reply_to = message
        .in_reply_to
        .map(clean_message_id)
        .unwrap_or_default();
    if !in_reply_to.is_empty() {
        write_header(&mut output, "In-Reply-To", &[format!("<{in_reply_to}>")]);
    }
    let references: Vec<String> = message
        .references
        .iter()
        .map(|identifier| clean_message_id(identifier))
        .filter(|identifier| !identifier.is_empty())
        .map(|identifier| format!("<{identifier}>"))
        .collect();
    if !references.is_empty() {
        write_header(&mut output, "References", &references);
    }

    output.push_str("MIME-Version: 1.0\r\n");
    if let Some(calendar) = calendar {
        write_calendar_body(&mut output, message, calendar);
        return output.into_bytes();
    }
    if attachments.is_empty() {
        write_body(&mut output, message);
        return output.into_bytes();
    }
    let boundary = new_boundary();
    output.push_str(&format!(
        "Content-Type: multipart/mixed; boundary=\"{boundary}\"\r\n\r\n"
    ));
    output.push_str(&format!("--{boundary}\r\n"));
    write_body(&mut output, message);
    for attachment in attachments {
        output.push_str(&format!("--{boundary}\r\n"));
        write_attachment_headers(&mut output, attachment);
        write_base64(&mut output, attachment.bytes);
    }
    output.push_str(&format!("--{boundary}--\r\n"));
    output.into_bytes()
}

fn write_calendar_body(output: &mut String, message: &Composition<'_>, calendar: &str) {
    let boundary = new_boundary();
    output.push_str(&format!(
        "Content-Type: multipart/alternative; boundary=\"{boundary}\"\r\n\r\n"
    ));
    output.push_str(&format!("--{boundary}\r\n"));
    write_text_part(output, "plain", message.text);
    output.push_str(&format!("--{boundary}\r\n"));
    write_text_part(output, "calendar; method=REPLY", calendar);
    output.push_str(&format!("--{boundary}--\r\n"));
}

fn write_body(output: &mut String, message: &Composition<'_>) {
    let Some(html) = message.html else {
        write_text_part(output, "plain", message.text);
        return;
    };
    let boundary = new_boundary();
    output.push_str(&format!(
        "Content-Type: multipart/alternative; boundary=\"{boundary}\"\r\n\r\n"
    ));
    output.push_str(&format!("--{boundary}\r\n"));
    write_text_part(output, "plain", message.text);
    output.push_str(&format!("--{boundary}\r\n"));
    write_html_part(output, html, &clean_message_id(message.message_id));
    output.push_str(&format!("--{boundary}--\r\n"));
}

fn write_html_part(output: &mut String, html: &str, content_id_seed: &str) {
    let seed = if content_id_seed.is_empty() {
        FALLBACK_MESSAGE_ID_DOMAIN
    } else {
        content_id_seed
    };
    let (markup, images) = crate::rich_body::mail_html(html, seed);
    if images.is_empty() {
        write_text_part(output, "html", &markup);
        return;
    }
    let boundary = new_boundary();
    output.push_str(&format!(
        "Content-Type: multipart/related; type=\"text/html\"; boundary=\"{boundary}\"\r\n\r\n"
    ));
    output.push_str(&format!("--{boundary}\r\n"));
    write_text_part(output, "html", &markup);
    for image in &images {
        output.push_str(&format!("--{boundary}\r\n"));
        write_image_part(output, image);
    }
    output.push_str(&format!("--{boundary}--\r\n"));
}

fn write_image_part(output: &mut String, image: &crate::rich_body::RelatedImage) {
    output.push_str(&format!("Content-Type: {}\r\n", image.content_type));
    output.push_str(&format!("Content-ID: <{}>\r\n", image.content_id));
    output.push_str("Content-Disposition: inline\r\n");
    output.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
    let mut rest = image.base64.as_str();
    while !rest.is_empty() {
        let (line, remaining) = rest.split_at(rest.len().min(MAX_BASE64_LINE));
        output.push_str(line);
        output.push_str("\r\n");
        rest = remaining;
    }
}

fn write_text_part(output: &mut String, subtype: &str, text: &str) {
    output.push_str(&format!("Content-Type: text/{subtype}; charset=utf-8\r\n"));
    output.push_str("Content-Transfer-Encoding: quoted-printable\r\n\r\n");
    write_quoted_printable(output, text);
}

/// A multipart boundary that cannot occur in the parts: it contains `=_`, which
/// neither quoted-printable (it escapes `=`) nor base64 (no `_`) ever writes, and a
/// random part so a hostile message cannot be built to contain it.
fn new_boundary() -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(SEQUENCE.fetch_add(1, Ordering::Relaxed));
    format!("=_hotkey_{:016x}", hasher.finish())
}

/// `Content-Type`, `Content-Disposition` and the transfer encoding of one file. A name
/// that is not plain ASCII is written in RFC 2231 form (`name*=UTF-8''...`), which
/// every current mail reader understands; an ASCII name is a plain quoted string.
fn write_attachment_headers(output: &mut String, attachment: &ComposedAttachment<'_>) {
    let name = super::clean_file_name(attachment.file_name);
    let content_type = super::clean_content_type(attachment.content_type);
    let (name_parameter, filename_parameter) = if name.is_ascii() {
        (format!("name=\"{name}\""), format!("filename=\"{name}\""))
    } else {
        let mut encoded = String::from("UTF-8''");
        for byte in name.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                encoded.push(char::from(byte));
            } else {
                encoded.push_str(&format!("%{byte:02X}"));
            }
        }
        (format!("name*={encoded}"), format!("filename*={encoded}"))
    };
    output.push_str(&format!(
        "Content-Type: {content_type};\r\n {name_parameter}\r\n"
    ));
    output.push_str(&format!(
        "Content-Disposition: attachment;\r\n {filename_parameter}\r\n"
    ));
    output.push_str("Content-Transfer-Encoding: base64\r\n\r\n");
}

/// Base64 in lines of 76 characters, each ended by CRLF.
fn write_base64(output: &mut String, bytes: &[u8]) {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    const LINE_BYTES: usize = 57;
    output.reserve(bytes.len() / 3 * 4 + bytes.len() / LINE_BYTES * 2 + 8);
    for line in bytes.chunks(LINE_BYTES) {
        for group in line.chunks(3) {
            let value = (u32::from(group[0]) << 16)
                | (u32::from(group.get(1).copied().unwrap_or(0)) << 8)
                | u32::from(group.get(2).copied().unwrap_or(0));
            for position in 0..4 {
                if position <= group.len() {
                    let index =
                        usize::try_from((value >> (18 - 6 * position)) & 0x3f).unwrap_or_default();
                    output.push(char::from(ALPHABET[index]));
                } else {
                    output.push('=');
                }
            }
        }
        output.push_str("\r\n");
    }
}

/// A new `Message-ID` value without angle brackets: `<random>.<sequence>.<millis>@<domain>`.
///
/// It is unique within the process (a sequence number) and, with overwhelming
/// probability, across processes and devices (64 bits from a randomly keyed hash
/// of the process ID, sequence and time, plus the time itself). `domain` is
/// normally the sender's; characters not valid in a domain are removed.
#[must_use]
pub fn new_message_id(domain: &str) -> String {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);
    // Relaxed suffices: the counter only has to hand out distinct values.
    let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
    // A clock before 1970 only weakens the time component, not uniqueness.
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();

    // Each RandomState is keyed from OS randomness, so this is unpredictable and
    // differs between processes even when they share a clock and process ID.
    let mut hasher = RandomState::new().build_hasher();
    hasher.write_u32(std::process::id());
    hasher.write_u64(sequence);
    hasher.write_u128(since_epoch.as_nanos());
    let random = hasher.finish();

    let millis = since_epoch.as_millis();
    let domain = message_id_domain(domain);
    format!("{random:016x}.{sequence:x}.{millis}@{domain}")
}

/// The subject for a reply: `Re: ` and the subject without any reply prefixes it
/// already has (`Re:`, `RE:`, `Re[2]:`, `Re(2):`), so replies never pile up `Re: Re:`.
#[must_use]
pub fn reply_subject(subject: &str) -> String {
    with_prefix("Re:", strip_prefixes(subject, &["re"]))
}

/// The subject for a forward: `Fwd: ` and the subject without any forward
/// prefixes it already has (`Fwd:`, `Fw:`, `FWD[2]:`).
#[must_use]
pub fn forward_subject(subject: &str) -> String {
    with_prefix("Fwd:", strip_prefixes(subject, &["fwd", "fw"]))
}

/// Whether `identifier` (without angle brackets) is safe to write in a header.
/// Legacy identifiers without `@` are accepted, since replies must thread with them.
pub(super) fn is_valid_message_id(identifier: &str) -> bool {
    !identifier.is_empty() && !identifier.chars().any(is_forbidden_in_message_id)
}

fn is_forbidden_in_message_id(character: char) -> bool {
    character.is_whitespace() || character.is_control() || matches!(character, '<' | '>')
}

// ---------------------------------------------------------------------------
// Headers
// ---------------------------------------------------------------------------

/// Writes `Name: token token ...`, folding before a token when the line would
/// otherwise pass [`MAX_HEADER_LINE`]. Tokens are joined by single spaces;
/// folding turns that space into CRLF and a space, which unfolding undoes.
fn write_header(output: &mut String, name: &str, tokens: &[String]) {
    output.push_str(name);
    output.push(':');
    let mut line_length = name.len() + 1;
    for token in tokens {
        let fits = line_length + 1 + token.len() <= MAX_HEADER_LINE;
        // Never fold before an empty token (from a run of spaces): the folded line
        // would hold only whitespace, which RFC 5322 does not allow.
        if !fits && !token.is_empty() {
            output.push_str("\r\n");
            line_length = 0;
        }
        output.push(' ');
        output.push_str(token);
        line_length += 1 + token.len();
    }
    output.push_str("\r\n");
}

fn write_address_header_if_any(output: &mut String, name: &str, addresses: &[Address]) {
    let tokens = address_list_tokens(addresses);
    if !tokens.is_empty() {
        write_header(output, name, &tokens);
    }
}

/// The tokens of a comma-separated mailbox list. Addresses with nothing usable
/// left after cleaning are skipped.
fn address_list_tokens(addresses: &[Address]) -> Vec<String> {
    let mut tokens: Vec<String> = Vec::new();
    for mailbox in addresses.iter().map(mailbox_tokens) {
        if mailbox.is_empty() {
            continue;
        }
        if let Some(previous_mailbox_end) = tokens.last_mut() {
            previous_mailbox_end.push(',');
        }
        tokens.extend(mailbox);
    }
    tokens
}

/// `address` alone, or the display name's tokens followed by `<address>`.
fn mailbox_tokens(mailbox: &Address) -> Vec<String> {
    let address: String = mailbox
        .address
        .chars()
        .filter(|character| !is_forbidden_in_address(*character))
        .collect();
    if address.is_empty() {
        return Vec::new();
    }
    let name = mailbox
        .name
        .as_deref()
        .map(clean_header_text)
        .unwrap_or_default();
    if name.is_empty() {
        return vec![address];
    }
    let mut tokens = phrase_tokens(&name);
    tokens.push(format!("<{address}>"));
    tokens
}

/// A display name as RFC 5322 phrase tokens: plain words when it holds only
/// atext, a quoted string when it holds specials such as `,` or `.`, and encoded
/// words when it is not ASCII.
fn phrase_tokens(name: &str) -> Vec<String> {
    if needs_encoded_words(name) {
        return encoded_words(name);
    }
    if name
        .chars()
        .all(|character| character == ' ' || is_atext(character))
    {
        return name.split_whitespace().map(str::to_owned).collect();
    }
    let quoted = quoted_string(name);
    if quoted.len() > MAX_PLAIN_WORD {
        // A quoted string cannot be folded safely, but encoded words can.
        return encoded_words(name);
    }
    vec![quoted]
}

/// A subject's tokens: its space-separated words (empty words keep runs of
/// spaces), or encoded words when it is not plain ASCII.
fn unstructured_tokens(text: &str) -> Vec<String> {
    let text = clean_header_text(text);
    if text.is_empty() {
        return Vec::new();
    }
    if needs_encoded_words(&text) {
        return encoded_words(&text);
    }
    text.split(' ').map(str::to_owned).collect()
}

/// Whether text must be written as encoded words: it is not ASCII, it contains
/// `=?` (which a reader would try to decode), or it has a word too long to fold.
fn needs_encoded_words(text: &str) -> bool {
    !text.is_ascii()
        || text.contains("=?")
        || text.split(' ').any(|word| word.len() > MAX_PLAIN_WORD)
}

/// Replaces control characters (line breaks above all) with spaces and trims.
fn clean_header_text(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    cleaned.trim().to_owned()
}

fn clean_message_id(identifier: &str) -> String {
    identifier
        .chars()
        .filter(|character| !is_forbidden_in_message_id(*character))
        .collect()
}

/// RFC 5322 atext: the characters allowed in an unquoted word.
fn is_atext(character: char) -> bool {
    character.is_ascii_alphanumeric() || "!#$%&'*+-/=?^_`{|}~".contains(character)
}

fn quoted_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    quoted
}

/// `text` as RFC 2047 `B` encoded words of at most [`MAX_ENCODED_WORD`]
/// characters, split between characters so no word holds part of a UTF-8
/// sequence (RFC 2047 section 5 requires each word to decode on its own).
/// Spaces are encoded too: readers drop the whitespace between encoded words.
fn encoded_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut chunk_start = 0;
    let mut chunk_end = 0;
    for (index, character) in text.char_indices() {
        let character_end = index + character.len_utf8();
        if character_end - chunk_start > MAX_ENCODED_WORD_BYTES {
            words.push(encoded_word(&text[chunk_start..chunk_end]));
            chunk_start = chunk_end;
        }
        chunk_end = character_end;
    }
    if chunk_end > chunk_start {
        words.push(encoded_word(&text[chunk_start..chunk_end]));
    }
    words
}

fn encoded_word(text: &str) -> String {
    format!(
        "{ENCODED_WORD_START}{}{ENCODED_WORD_END}",
        base64(text.as_bytes())
    )
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let first = group[0];
        let second = group.get(1).copied().unwrap_or(0);
        let third = group.get(2).copied().unwrap_or(0);
        let combined = (u32::from(first) << 16) | (u32::from(second) << 8) | u32::from(third);
        // Each index is masked to six bits, so it is always within the alphabet.
        let sextet = |shift: u32| char::from(ALPHABET[((combined >> shift) & 0x3f) as usize]);
        encoded.push(sextet(18));
        encoded.push(sextet(12));
        encoded.push(if group.len() > 1 { sextet(6) } else { '=' });
        encoded.push(if group.len() > 2 { sextet(0) } else { '=' });
    }
    encoded
}

/// The domain characters a dot-atom allows, keeping it to letters, digits and
/// hyphens between single dots.
fn message_id_domain(domain: &str) -> String {
    let labels: Vec<String> = domain
        .split('.')
        .map(|label| {
            label
                .chars()
                .filter(|character| character.is_ascii_alphanumeric() || *character == '-')
                .collect::<String>()
        })
        .filter(|label| !label.is_empty())
        .collect();
    if labels.is_empty() {
        FALLBACK_MESSAGE_ID_DOMAIN.to_owned()
    } else {
        labels.join(".")
    }
}

// ---------------------------------------------------------------------------
// Date
// ---------------------------------------------------------------------------

/// RFC 5322 date-time in UTC, such as `Thu, 01 Jan 1970 00:00:00 +0000`.
fn format_date(milliseconds_since_epoch: i64) -> String {
    let seconds_since_epoch = milliseconds_since_epoch.div_euclid(1000);
    let days_since_epoch = seconds_since_epoch.div_euclid(86_400);
    let second_of_day = seconds_since_epoch.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days_since_epoch);

    // 1970-01-01 was a Thursday (index 4). rem_euclid keeps the index in 0..7 and
    // the month in 1..=12, so both casts are lossless.
    let weekday = WEEKDAYS[(days_since_epoch + 4).rem_euclid(7) as usize];
    let month_name = MONTHS[(month - 1) as usize];
    let hour = second_of_day / 3600;
    let minute = second_of_day % 3600 / 60;
    let second = second_of_day % 60;
    format!("{weekday}, {day:02} {month_name} {year:04} {hour:02}:{minute:02}:{second:02} +0000")
}

/// A UTC instant as an iCalendar date-time (`20261203T150000Z`).
pub(crate) fn ical_utc(milliseconds_since_epoch: i64) -> String {
    let seconds_since_epoch = milliseconds_since_epoch.div_euclid(1000);
    let (year, month, day) = civil_from_days(seconds_since_epoch.div_euclid(86_400));
    let second_of_day = seconds_since_epoch.rem_euclid(86_400);
    format!(
        "{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z",
        second_of_day / 3600,
        second_of_day % 3600 / 60,
        second_of_day % 60
    )
}

/// The proleptic Gregorian (year, month 1..=12, day 1..=31) of a day count since
/// 1970-01-01: Howard Hinnant's `civil_from_days`, which counts in 400-year eras
/// starting on 1 March so leap days fall at the end of each year.
fn civil_from_days(days_since_epoch: i64) -> (i64, i64, i64) {
    // Days from 0000-03-01 to 1970-01-01.
    let days = days_since_epoch + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097; // 0..=146_096
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365; // 0..=399
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100); // 0..=365
    let shifted_month = (5 * day_of_year + 2) / 153; // 0..=11, March is 0
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

// ---------------------------------------------------------------------------
// Quoted-printable body
// ---------------------------------------------------------------------------

/// Appends `text` in quoted-printable (RFC 2045 section 6.7) with CRLF line
/// endings. A final line break in `text` ends the last line rather than adding an
/// empty one, and a body without one gains one, as the message must end in CRLF.
fn write_quoted_printable(output: &mut String, text: &str) {
    for line in body_lines(text) {
        write_quoted_printable_line(output, line.as_bytes());
        output.push_str("\r\n");
    }
}

/// Splits on CRLF, LF and lone CR alike, so mixed line endings all become CRLF.
fn body_lines(text: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let Some(break_start) = rest.find(['\r', '\n']) else {
            lines.push(rest);
            break;
        };
        lines.push(&rest[..break_start]);
        let break_length = if rest[break_start..].starts_with("\r\n") {
            2
        } else {
            1
        };
        rest = &rest[break_start + break_length..];
    }
    lines
}

/// One encoded line, with soft line breaks (`=` CRLF) keeping each physical line
/// within [`MAX_QUOTED_PRINTABLE_LINE`] characters, the `=` included. An escape
/// is never split.
fn write_quoted_printable_line(output: &mut String, line: &[u8]) {
    let mut physical_line_length = 0;
    for index in 0..line.len() {
        let is_last_byte = index + 1 == line.len();
        // Every physical line but the last needs room for its soft-break `=`.
        let limit = if is_last_byte {
            MAX_QUOTED_PRINTABLE_LINE
        } else {
            MAX_QUOTED_PRINTABLE_LINE - 1
        };
        let mut unit = QuotedPrintableUnit::of(line, index, physical_line_length == 0);
        if physical_line_length + unit.len() > limit {
            output.push_str("=\r\n");
            physical_line_length = 0;
            unit = QuotedPrintableUnit::of(line, index, true);
        }
        unit.write_to(output);
        physical_line_length += unit.len();
    }
}

/// One byte of a quoted-printable line: itself, or `=XX`.
#[derive(Clone, Copy)]
enum QuotedPrintableUnit {
    Literal(u8),
    Escaped(u8),
}

impl QuotedPrintableUnit {
    /// How to write `line[index]`.
    fn of(line: &[u8], index: usize, at_physical_line_start: bool) -> Self {
        let byte = line[index];
        let is_last_byte = index + 1 == line.len();
        let is_whitespace = matches!(byte, b' ' | b'\t');
        let is_printable = matches!(byte, b'!'..=b'~') && byte != b'=';
        // Mail software that stores messages in mbox files rewrites lines starting
        // with "From " (to ">From "), and SMTP treats a lone "." as the end of the
        // message; escaping the first character makes both lines safe in transit.
        let needs_line_start_protection =
            at_physical_line_start && (byte == b'.' || line[index..].starts_with(b"From "));
        // Whitespace at the end of a line may be stripped in transit, so it is
        // escaped there and only there.
        let is_literal =
            (is_printable || (is_whitespace && !is_last_byte)) && !needs_line_start_protection;
        if is_literal {
            Self::Literal(byte)
        } else {
            Self::Escaped(byte)
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Literal(_) => 1,
            Self::Escaped(_) => 3,
        }
    }

    fn write_to(self, output: &mut String) {
        const HEX_DIGITS: &[u8; 16] = b"0123456789ABCDEF";
        match self {
            Self::Literal(byte) => output.push(char::from(byte)),
            Self::Escaped(byte) => {
                output.push('=');
                output.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
                output.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Subjects
// ---------------------------------------------------------------------------

/// `subject` trimmed, without any leading prefixes made of one of `words`
/// (compared ignoring ASCII case), an optional `[n]` or `(n)` count, optional
/// spaces and a colon.
fn strip_prefixes<'a>(subject: &'a str, words: &[&str]) -> &'a str {
    let mut rest = subject.trim();
    while let Some(after_prefix) = strip_one_prefix(rest, words) {
        rest = after_prefix.trim_start();
    }
    rest
}

fn strip_one_prefix<'a>(subject: &'a str, words: &[&str]) -> Option<&'a str> {
    words.iter().find_map(|word| {
        let candidate = subject.get(..word.len())?;
        if !candidate.eq_ignore_ascii_case(word) {
            return None;
        }
        let after_word = strip_count(&subject[word.len()..]);
        after_word.trim_start_matches(' ').strip_prefix(':')
    })
}

/// Removes a leading `[digits]` or `(digits)`, as in `Re[2]:`.
fn strip_count(text: &str) -> &str {
    for (open, close) in [('[', ']'), ('(', ')')] {
        let Some(inside) = text.strip_prefix(open) else {
            continue;
        };
        let Some(close_index) = inside.find(close) else {
            continue;
        };
        let count = &inside[..close_index];
        if !count.is_empty() && count.bytes().all(|byte| byte.is_ascii_digit()) {
            return &inside[close_index + 1..];
        }
    }
    text
}

fn with_prefix(prefix: &str, subject: &str) -> String {
    if subject.is_empty() {
        prefix.to_owned()
    } else {
        format!("{prefix} {subject}")
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::super::parse;
    use super::*;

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

    /// A composition with fixed, synthetic values; tests override fields.
    fn composition<'a>(from: &'a Address, to: &'a [Address]) -> Composition<'a> {
        Composition {
            from,
            to,
            cc: &[],
            bcc: &[],
            subject: "Plans for Thursday",
            text: "See you at ten.",
            html: None,
            message_id: "fixed-1@example.test",
            in_reply_to: None,
            references: &[],
            date: 1_700_000_000_000,
        }
    }

    fn composed_text(message: &Composition<'_>) -> String {
        String::from_utf8(compose(message)).expect("composed messages are UTF-8")
    }

    /// The header block, unfolded, one field per entry.
    fn header_fields(raw: &str) -> Vec<String> {
        let (headers, _body) = raw.split_once("\r\n\r\n").expect("a header block");
        let mut fields: Vec<String> = Vec::new();
        for line in headers.split("\r\n") {
            match fields.last_mut() {
                Some(field) if line.starts_with(' ') => field.push_str(line),
                _ => fields.push(line.to_owned()),
            }
        }
        fields
    }

    fn header_lines(raw: &str) -> Vec<&str> {
        let (headers, _body) = raw.split_once("\r\n\r\n").expect("a header block");
        headers.split("\r\n").collect()
    }

    fn body_of(raw: &str) -> &str {
        raw.split_once("\r\n\r\n").expect("a body").1
    }

    /// Line endings as LF and without the final line break, to compare decoded
    /// bodies with what was typed.
    fn normalised(text: &str) -> String {
        let unified = text.replace("\r\n", "\n").replace('\r', "\n");
        unified.strip_suffix('\n').unwrap_or(&unified).to_owned()
    }

    #[test]
    fn a_message_round_trips_through_parse() {
        let from = named("Ana Silva", "ana@example.test");
        let to = [named("Ben", "ben@example.test"), bare("cy@example.test")];
        let cc = [named("Dee", "dee@example.test"), bare("BEN@example.test")];
        let references = [
            "root@example.test".to_owned(),
            "middle@example.test".to_owned(),
        ];
        let message = Composition {
            cc: &cc,
            in_reply_to: Some("middle@example.test"),
            references: &references,
            ..composition(&from, &to)
        };

        let parsed = parse(&compose(&message));

        assert_eq!(parsed.sender, from);
        assert_eq!(parsed.subject, "Plans for Thursday");
        assert_eq!(normalised(&parsed.body), "See you at ten.");
        assert_eq!(parsed.sent_at, Some(1_700_000_000_000));
        assert_eq!(parsed.message_id.as_deref(), Some("fixed-1@example.test"));
        assert_eq!(parsed.reply_to, std::slice::from_ref(&from));
        assert_eq!(
            parsed.recipients,
            [
                named("Ben", "ben@example.test"),
                bare("cy@example.test"),
                named("Dee", "dee@example.test"),
            ],
            "To then Cc, with the differently cased duplicate dropped"
        );
        assert_eq!(parsed.references, references);
    }

    #[test]
    fn non_ascii_subjects_and_names_round_trip() {
        let subjects = [
            "Café mañana à São Paulo",
            "🎉 Party 🎉 at the 🏖️ beach — bring 🍉",
            "日本語の件名はとても長くなることがありますので、正しく分割されなければなりません。もっと長く、もっと長く。",
            "Looks like an encoded word =?UTF-8?B?eA==?= but is not",
            "A subject with a very long unbreakable token https://example.test/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
            "Spaced   out    words",
        ];
        let from = named("Zoë Ñúñez-Ø 👩‍💻", "zoe@example.test");
        let to = [named("Søren, \"the\" Kierkegaard", "soren@example.test")];
        for subject in subjects {
            let message = Composition {
                subject,
                ..composition(&from, &to)
            };
            let parsed = parse(&compose(&message));
            assert_eq!(parsed.subject, subject);
            assert_eq!(parsed.reply_to, std::slice::from_ref(&from));
            assert_eq!(parsed.recipients, to);
        }
    }

    #[test]
    fn ascii_names_with_specials_are_quoted_and_round_trip() {
        let from = named("Silva, Ana (Work) \"AS\" \\ team", "ana@example.test");
        let to = [
            named("J. R. R. Tolkien", "jrr@example.test"),
            named("Plain Name", "plain@example.test"),
        ];
        let raw = composed_text(&composition(&from, &to));
        assert!(
            header_fields(&raw).iter().any(|field| field
                == "To: \"J. R. R. Tolkien\" <jrr@example.test>, Plain Name <plain@example.test>"),
            "{raw}"
        );
        let parsed = parse(raw.as_bytes());
        assert_eq!(parsed.reply_to, std::slice::from_ref(&from));
        assert_eq!(parsed.recipients, to);
    }

    #[test]
    fn bodies_round_trip_through_quoted_printable() {
        let long_line = "word ".repeat(60) + "end";
        let bodies = [
            String::from("Plain text."),
            long_line.clone(),
            "x".repeat(500),
            "From the start\nFrom here too\n.\n.. dots\n>From quoted".to_owned(),
            "trailing spaces   \ntrailing tab\t\nnone".to_owned(),
            "a = b, c == d, =?UTF-8?B?eA==?= and =3D stays".to_owned(),
            "windows\r\nunix\nold mac\rmixed\r\n\r\nblank lines\n\n".to_owned(),
            "Café, naïve, 日本語, emoji 🎉🎉🎉 ".repeat(8),
            String::new(),
        ];
        let from = bare("ana@example.test");
        let to = [bare("ben@example.test")];
        for text in &bodies {
            let message = Composition {
                text,
                ..composition(&from, &to)
            };
            let parsed = parse(&compose(&message));
            assert_eq!(normalised(&parsed.body), normalised(text), "{text:?}");
        }
    }

    #[test]
    fn quoted_printable_lines_stay_within_76_characters() {
        let text = format!(
            "{}\n{}\n{}\nFrom {}\n{}=\n",
            "a".repeat(300),
            "é".repeat(100),
            "a ".repeat(100),
            "b".repeat(90),
            "=".repeat(80)
        );
        let from = bare("ana@example.test");
        let to = [bare("ben@example.test")];
        let raw = composed_text(&Composition {
            text: &text,
            ..composition(&from, &to)
        });
        for line in body_of(&raw).split("\r\n") {
            assert!(line.len() <= 76, "{} characters: {line}", line.len());
            assert!(!line.ends_with(' ') && !line.ends_with('\t'), "{line:?}");
            assert!(!line.starts_with("From "), "{line:?}");
            assert!(line.is_ascii());
        }
    }

    #[test]
    fn quoted_printable_escapes_what_rfc_2045_requires() {
        let mut encoded = String::new();
        write_quoted_printable(&mut encoded, "a=b é \nFrom x\n.\ntab\t");
        assert_eq!(encoded, "a=3Db =C3=A9=20\r\n=46rom x\r\n=2E\r\ntab=09\r\n");
    }

    #[test]
    fn encoded_words_are_at_most_75_characters_and_whole_characters() {
        let text = "😀é".repeat(40);
        let words = encoded_words(&text);
        assert!(words.len() > 1);
        let mut decoded_one_by_one = String::new();
        for word in &words {
            assert!(word.len() <= 75, "{} characters: {word}", word.len());
            assert!(word.starts_with("=?UTF-8?B?") && word.ends_with("?="));
            // Each word decodes on its own only if it holds whole characters.
            let alone = format!("Subject: {word}\r\n\r\n");
            decoded_one_by_one.push_str(&parse(alone.as_bytes()).subject);
        }
        assert_eq!(decoded_one_by_one, text);
        let message = format!("Subject: {}\r\n\r\n", words.join(" "));
        assert_eq!(parse(message.as_bytes()).subject, text);
    }

    #[test]
    fn long_headers_are_folded_within_78_characters() {
        let from = named("Ana Silva", "ana@example.test");
        let to: Vec<Address> = (0..30)
            .map(|index| {
                named(
                    &format!("Person Number {index}"),
                    &format!("person{index}@example.test"),
                )
            })
            .collect();
        let references: Vec<String> = (0..20)
            .map(|index| format!("message-{index}@example.test"))
            .collect();
        let subject = "A rather long subject that keeps going well past the recommended line length of seventy-eight";
        let raw = composed_text(&Composition {
            subject,
            references: &references,
            ..composition(&from, &to)
        });
        for line in header_lines(&raw) {
            assert!(line.len() <= 78, "{} characters: {line}", line.len());
            assert!(!line.trim().is_empty(), "no whitespace-only line");
        }
        let parsed = parse(raw.as_bytes());
        assert_eq!(parsed.subject, subject);
        assert_eq!(parsed.recipients, to);
        assert_eq!(parsed.references, references);
    }

    #[test]
    fn the_message_has_the_required_mime_headers_and_crlf_line_endings() {
        let from = bare("ana@example.test");
        let to = [bare("ben@example.test")];
        let raw = composed_text(&Composition {
            text: "one\ntwo\rthree",
            ..composition(&from, &to)
        });
        let fields = header_fields(&raw);
        for expected in [
            "Date: Tue, 14 Nov 2023 22:13:20 +0000",
            "From: ana@example.test",
            "To: ben@example.test",
            "Subject: Plans for Thursday",
            "Message-ID: <fixed-1@example.test>",
            "MIME-Version: 1.0",
            "Content-Type: text/plain; charset=utf-8",
            "Content-Transfer-Encoding: quoted-printable",
        ] {
            assert!(
                fields.iter().any(|field| field == expected),
                "missing {expected}: {raw}"
            );
        }
        for absent in ["Cc:", "Bcc:", "In-Reply-To:", "References:"] {
            assert!(
                !fields.iter().any(|field| field.starts_with(absent)),
                "{absent} present"
            );
        }
        assert_eq!(
            raw.matches('\n').count(),
            raw.matches("\r\n").count(),
            "only CRLF"
        );
        assert_eq!(
            raw.matches('\r').count(),
            raw.matches("\r\n").count(),
            "only CRLF"
        );
        assert_eq!(body_of(&raw), "one\r\ntwo\r\nthree\r\n");
    }

    #[test]
    fn blind_recipients_are_written_for_the_provider_to_strip() {
        let from = bare("ana@example.test");
        let to = [bare("ben@example.test")];
        let bcc = [named("Secret Sharer", "hidden@example.test")];
        let raw = composed_text(&Composition {
            bcc: &bcc,
            ..composition(&from, &to)
        });
        assert!(
            header_fields(&raw)
                .iter()
                .any(|field| field == "Bcc: Secret Sharer <hidden@example.test>")
        );
        assert_eq!(
            parse(raw.as_bytes()).recipients,
            to,
            "Bcc is not a visible recipient"
        );
    }

    #[test]
    fn header_injection_is_neutralised() {
        let from = Address {
            name: Some("Ana\r\nBcc: victim@example.test".to_owned()),
            address: "ana@example.test\r\nX-Injected: yes".to_owned(),
        };
        let to = [Address {
            name: Some("Ben\nX-Injected: name".to_owned()),
            address: "ben@example.test\nBcc: second@example.test".to_owned(),
        }];
        let references = ["root@example.test>\r\nX-Injected: ref".to_owned()];
        let raw = composed_text(&Composition {
            subject: "Hello\r\nBcc: victim@example.test\r\n\r\nInjected body",
            message_id: "id@example.test>\r\nX-Injected: id",
            in_reply_to: Some("parent@example.test\nX-Injected: parent"),
            references: &references,
            ..composition(&from, &to)
        });
        for line in header_lines(&raw) {
            assert!(
                !line.starts_with("Bcc") && !line.starts_with("X-Injected"),
                "injected header line: {line:?}"
            );
        }
        let parsed = parse(raw.as_bytes());
        assert_eq!(
            parsed.subject,
            "Hello  Bcc: victim@example.test    Injected body"
        );
        assert_eq!(normalised(&parsed.body), "See you at ten.");
        // The injected text was glued into the address, which no longer parses as
        // one: the smuggled recipient never becomes a recipient of its own.
        assert!(
            parsed
                .recipients
                .iter()
                .all(|recipient| recipient.address != "second@example.test"),
            "no smuggled recipient"
        );
        assert!(!raw.contains("<second@example.test>"));
    }

    #[test]
    fn known_timestamps_format_as_rfc_5322_dates() {
        let cases = [
            (0, "Thu, 01 Jan 1970 00:00:00 +0000"),
            (1_700_000_000_000, "Tue, 14 Nov 2023 22:13:20 +0000"),
            (1_700_000_000_999, "Tue, 14 Nov 2023 22:13:20 +0000"),
            (-1, "Wed, 31 Dec 1969 23:59:59 +0000"),
            // Leap days: a year divisible by 4, by 400, and the turn of a century.
            (951_782_400_000, "Tue, 29 Feb 2000 00:00:00 +0000"),
            (1_709_164_800_000, "Thu, 29 Feb 2024 00:00:00 +0000"),
            (1_709_251_199_000, "Thu, 29 Feb 2024 23:59:59 +0000"),
            (1_709_251_200_000, "Fri, 01 Mar 2024 00:00:00 +0000"),
            (4_107_542_400_000, "Mon, 01 Mar 2100 00:00:00 +0000"),
            (1_735_603_200_000, "Tue, 31 Dec 2024 00:00:00 +0000"),
            (253_402_300_799_000, "Fri, 31 Dec 9999 23:59:59 +0000"),
        ];
        for (milliseconds, expected) in cases {
            assert_eq!(format_date(milliseconds), expected, "{milliseconds}");
        }
    }

    #[test]
    fn message_ids_are_unique_and_valid() {
        let mut seen = HashSet::new();
        for _ in 0..10_000 {
            let identifier = new_message_id("example.test");
            assert!(identifier.ends_with("@example.test"), "{identifier}");
            assert!(is_valid_message_id(&identifier), "{identifier}");
            assert!(
                identifier
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric() || ".@-".contains(character)),
                "{identifier}"
            );
            assert!(seen.insert(identifier), "duplicate message ID");
        }
    }

    #[test]
    fn message_id_domains_are_cleaned() {
        assert!(new_message_id("mail.example.test").ends_with("@mail.example.test"));
        assert!(new_message_id("ex ample..test>\r\n").ends_with("@example.test"));
        assert!(new_message_id("").ends_with("@localhost"));
        assert!(new_message_id("<>").ends_with("@localhost"));
    }

    #[test]
    fn reply_subjects_have_exactly_one_prefix() {
        let cases = [
            ("Plans", "Re: Plans"),
            ("Re: Plans", "Re: Plans"),
            ("RE: Plans", "Re: Plans"),
            ("re:Plans", "Re: Plans"),
            ("Re: Re: RE: Plans", "Re: Plans"),
            ("Re[2]: Plans", "Re: Plans"),
            ("Re(3): Plans", "Re: Plans"),
            ("Re : Plans", "Re: Plans"),
            ("  Re:   Plans  ", "Re: Plans"),
            ("Fwd: Plans", "Re: Fwd: Plans"),
            ("Rex: Plans", "Re: Rex: Plans"),
            ("Regarding: Plans", "Re: Regarding: Plans"),
            ("Re[x]: Plans", "Re: Re[x]: Plans"),
            ("", "Re:"),
            ("Re:", "Re:"),
            ("Réunion", "Re: Réunion"),
        ];
        for (subject, expected) in cases {
            assert_eq!(reply_subject(subject), expected, "{subject:?}");
        }
    }

    #[test]
    fn forward_subjects_have_exactly_one_prefix() {
        let cases = [
            ("Plans", "Fwd: Plans"),
            ("Fwd: Plans", "Fwd: Plans"),
            ("FW: Plans", "Fwd: Plans"),
            ("Fw: fwd: Plans", "Fwd: Plans"),
            ("FWD[2]: Plans", "Fwd: Plans"),
            ("Re: Plans", "Fwd: Re: Plans"),
            ("Fwdx: Plans", "Fwd: Fwdx: Plans"),
            ("", "Fwd:"),
        ];
        for (subject, expected) in cases {
            assert_eq!(forward_subject(subject), expected, "{subject:?}");
        }
    }

    mod attachments {
        use super::*;

        fn written(bytes: &[u8]) -> String {
            let mut text = String::new();
            write_base64(&mut text, bytes);
            text
        }

        #[test]
        fn base64_matches_the_rfc_4648_test_vectors() {
            for (input, expected) in [
                (&b""[..], ""),
                (b"f", "Zg==\r\n"),
                (b"fo", "Zm8=\r\n"),
                (b"foo", "Zm9v\r\n"),
                (b"foob", "Zm9vYg==\r\n"),
                (b"fooba", "Zm9vYmE=\r\n"),
                (b"foobar", "Zm9vYmFy\r\n"),
            ] {
                assert_eq!(written(input), expected, "{input:?}");
            }
        }

        #[test]
        fn base64_lines_are_at_most_76_characters() {
            let text = written(&vec![0xAB; 1000]);
            assert!(text.lines().all(|line| line.len() <= 76));
            assert!(text.ends_with("\r\n"));
        }

        #[test]
        fn an_attachment_round_trips_through_the_parser() {
            let from = bare("me@example.test");
            let to = [bare("you@example.test")];
            let bytes: Vec<u8> = (0..=255).cycle().take(10_000).collect();
            let raw = compose_with_attachments(
                &composition(&from, &to),
                &[ComposedAttachment {
                    file_name: "q\u{e9}-plan.pdf",
                    content_type: "application/pdf",
                    bytes: &bytes,
                }],
            );

            let parsed = parse(&raw);
            assert_eq!(parsed.body.trim_end(), "See you at ten.");
            assert_eq!(parsed.attachments.len(), 1);
            assert_eq!(parsed.attachments[0].content_type, "application/pdf");
            assert_eq!(parsed.attachments[0].size, 10_000);
            assert_eq!(parsed.attachments[0].file_name, "q\u{e9}-plan.pdf");
            let part = parsed.attachments[0].part;
            assert_eq!(
                crate::mime::extract_attachment(&raw, part, 20_000),
                Some(bytes)
            );
        }

        #[test]
        fn body_alternatives_round_trip_with_and_without_attachments() {
            let from = bare("me@example.test");
            let to = [bare("you@example.test")];
            let html = "<p>See you at <strong>ten</strong>.</p>";
            let message = Composition {
                html: Some(html),
                ..composition(&from, &to)
            };
            let files = [ComposedAttachment {
                file_name: "plan.txt",
                content_type: "text/plain",
                bytes: b"the plan",
            }];

            for attachments in [&files[..0], &files[..]] {
                let raw = compose_with_attachments(&message, attachments);
                let parsed = mail_parser::MessageParser::default()
                    .parse(&raw)
                    .expect("composed MIME parses");
                assert_eq!(
                    parsed.body_text(0).as_deref().map(str::trim_end),
                    Some(message.text)
                );
                assert_eq!(
                    parsed.body_html(0).as_deref().map(str::trim_end),
                    Some(html)
                );
                let parsed = parse(&raw);
                assert_eq!(parsed.attachments.len(), attachments.len());
                if let Some(file) = parsed.attachments.first() {
                    assert_eq!(
                        crate::mime::extract_attachment(&raw, file.part, 100),
                        Some(b"the plan".to_vec())
                    );
                }
            }
        }

        #[test]
        fn no_attachments_gives_the_same_message_as_compose() {
            let from = bare("me@example.test");
            let to = [bare("you@example.test")];
            let message = composition(&from, &to);
            assert_eq!(compose_with_attachments(&message, &[]), compose(&message));
        }

        #[test]
        fn a_hostile_file_name_or_type_cannot_add_headers() {
            let from = bare("me@example.test");
            let to = [bare("you@example.test")];
            let raw = compose_with_attachments(
                &composition(&from, &to),
                &[ComposedAttachment {
                    file_name: "a\r\nBcc: attacker@example.test\r\n.txt",
                    content_type: "text/plain\r\nBcc: attacker@example.test",
                    bytes: b"x",
                }],
            );
            let text = String::from_utf8(raw).expect("ascii");
            assert!(!text.contains("\r\nBcc:"), "{text}");
            let parsed = parse(text.as_bytes());
            assert!(parsed.bcc.is_empty());
            assert_eq!(
                parsed.attachments[0].content_type,
                "application/octet-stream"
            );
        }

        #[test]
        fn the_boundary_differs_per_message_and_is_not_inside_the_content() {
            let from = bare("me@example.test");
            let to = [bare("you@example.test")];
            let file = ComposedAttachment {
                file_name: "a.bin",
                content_type: "application/octet-stream",
                bytes: b"=_hotkey_ in the content",
            };
            let first = compose_with_attachments(&composition(&from, &to), &[file]);
            let second = compose_with_attachments(&composition(&from, &to), &[file]);
            let boundary = |raw: &[u8]| {
                let text = String::from_utf8_lossy(raw).into_owned();
                text.split("boundary=\"")
                    .nth(1)
                    .and_then(|rest| rest.split('"').next())
                    .map(str::to_owned)
            };
            assert_ne!(boundary(&first), boundary(&second));
            // Base64 hides the literal bytes, so they never collide with the boundary.
            assert!(!String::from_utf8_lossy(&first).contains("in the content"));
        }
    }

    #[test]
    fn an_instant_is_written_as_an_icalendar_utc_time() {
        assert_eq!(super::ical_utc(1_796_310_000_000), "20261203T150000Z");
        assert_eq!(super::ical_utc(0), "19700101T000000Z");
    }
}
