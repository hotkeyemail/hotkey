//! Reading and writing RFC 5322 / MIME messages.
//!
//! Every provider can deliver and accept raw messages (Gmail as `format=RAW`,
//! IMAP as the message body, SMTP as the DATA payload), so the engine parses
//! incoming mail and composes outgoing mail itself instead of in each adapter.
//!
//! - [`parse`] reads a raw message. It never fails: malformed input yields
//!   whatever fields could be read, and empty values otherwise.
//! - [`parse_address_list`] reads what a person typed into To, Cc or Bcc.
//! - [`compose`] writes a plain-text message ready to hand to a provider.
//!
//! Parsed and composed values are message content. Never log them: types that hold
//! content do not implement `Debug`, or implement it without the content.

mod address;
pub(crate) use address::is_valid_address;
mod attachments;
mod compose;
mod invite;
mod parse;
mod unsubscribe;

pub use address::{Address, AddressError, MAX_RECIPIENTS, format_address_list, parse_address_list};
pub use attachments::{
    AttachmentInfo, FALLBACK_CONTENT_TYPE, FALLBACK_FILE_NAME, MAX_FILE_NAME_BYTES,
    attachment_file_name, clean_content_type, clean_file_name, extract as extract_attachment,
};
pub use compose::{
    ComposedAttachment, Composition, compose, compose_calendar_reply, compose_with_attachments,
    forward_subject, new_message_id, reply_subject,
};
pub(crate) use compose::{base64, ical_utc};
pub use invite::{CalendarInvite, InviteReply, InviteTime};
pub use parse::{ParsedMessage, parse};
pub use unsubscribe::Unsubscribe;

pub(crate) use attachments::parse_draft;
