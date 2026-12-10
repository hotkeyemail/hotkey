mod backfill;
mod code;
mod date;
mod meeting;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::fmt;

pub(crate) use backfill::BackfillTask;

use crate::{AccountId, Engine, Error, ThreadId};

pub(crate) const EXTRACTOR_VERSION: u32 = 4;
pub(crate) const BACKFILL_BATCH: u32 = 32;
pub(crate) const BACKFILL_WINDOW: i64 = 1024;
const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_SIGNALS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    VerificationCode,
    MeetingLink,
    Date,
}

impl SignalKind {
    pub(crate) fn as_column(self) -> &'static str {
        match self {
            Self::VerificationCode => "verification_code",
            Self::MeetingLink => "meeting_link",
            Self::Date => "date",
        }
    }

    pub(crate) fn from_column(column: &str) -> Option<Self> {
        match column {
            "verification_code" => Some(Self::VerificationCode),
            "meeting_link" => Some(Self::MeetingLink),
            "date" => Some(Self::Date),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Signal {
    pub kind: SignalKind,
    pub value: String,
    pub evidence: String,
    pub confidence: u8,
}

impl fmt::Debug for Signal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Signal")
            .field("kind", &self.kind)
            .field("confidence", &self.confidence)
            .finish_non_exhaustive()
    }
}

pub(crate) fn is_meeting_link(url: &str) -> bool {
    !meeting::meeting_links(url).is_empty()
}

pub(crate) fn extract(subject: &str, body: &str) -> Vec<Signal> {
    let text = bounded_text(subject, body);
    let mut signals = code::verification_codes(&text);
    signals.extend(meeting::meeting_links(&text));
    signals.extend(date::dates(&text));
    signals.sort_by_key(|signal| Reverse(signal.confidence));
    signals.truncate(MAX_SIGNALS);
    signals
}

fn bounded_text(subject: &str, body: &str) -> String {
    let subject = whole_tokens(subject);
    let body = whole_tokens(body);
    let mut text = String::with_capacity(subject.len() + 1 + body.len());
    text.push_str(subject);
    text.push('\n');
    text.push_str(body);
    text
}

fn whole_tokens(part: &str) -> &str {
    if part.len() <= MAX_TEXT_BYTES {
        return part;
    }
    let boundary = part.floor_char_boundary(MAX_TEXT_BYTES);
    let cut = &part[..boundary];
    if part[boundary..].starts_with(char::is_whitespace) {
        return cut;
    }
    cut.rfind(char::is_whitespace).map_or("", |end| &cut[..end])
}

impl Engine {
    /// The facts in the newest message of a conversation, most confident first. A
    /// message whose body has not downloaded, or that an older extractor analyzed,
    /// has none yet.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn thread_signals(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<Vec<Signal>, Error> {
        Ok(self.readable(account)?.thread_signals(thread).await?)
    }
}
