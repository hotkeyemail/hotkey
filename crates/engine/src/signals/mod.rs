mod code;
#[cfg(test)]
mod tests;

use std::cmp::Reverse;
use std::fmt;

use crate::{AccountId, Engine, Error, ThreadId};

pub(crate) const EXTRACTOR_VERSION: u32 = 1;
const MAX_TEXT_BYTES: usize = 64 * 1024;
const MAX_SIGNALS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalKind {
    VerificationCode,
}

impl SignalKind {
    pub(crate) fn as_column(self) -> &'static str {
        match self {
            Self::VerificationCode => "verification_code",
        }
    }

    pub(crate) fn from_column(column: &str) -> Option<Self> {
        match column {
            "verification_code" => Some(Self::VerificationCode),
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

pub(crate) fn extract(subject: &str, body: &str) -> Vec<Signal> {
    let text = bounded_text(subject, body);
    let mut signals = code::verification_codes(&text);
    signals.sort_by_key(|signal| Reverse(signal.confidence));
    signals.truncate(MAX_SIGNALS);
    signals
}

fn bounded_text(subject: &str, body: &str) -> String {
    let mut text = String::with_capacity(
        subject.len().min(MAX_TEXT_BYTES) + 1 + body.len().min(MAX_TEXT_BYTES),
    );
    text.push_str(&subject[..subject.floor_char_boundary(MAX_TEXT_BYTES)]);
    text.push('\n');
    text.push_str(&body[..body.floor_char_boundary(MAX_TEXT_BYTES)]);
    text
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
