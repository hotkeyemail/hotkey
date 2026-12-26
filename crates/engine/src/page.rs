//! Keyset pages: a list is read from its newest page towards older mail, and each page
//! is found from the position of a message rather than by counting, so pages stay stable
//! while synchronization inserts mail and pages from several accounts can be merged.
use crate::{AccountId, Error, MessageId};

/// The position of one message in newest-first order. Messages are ordered by
/// arrival time, then account, then message ID, so every position is distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PageCursor {
    /// Arrival time in milliseconds since the Unix epoch.
    pub received_at: i64,
    pub account_id: AccountId,
    pub message_id: MessageId,
}

/// Which page to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PagePosition {
    /// The newest conversations.
    Newest,
    /// Conversations older than the cursor: the next page.
    OlderThan(PageCursor),
}

/// A page position with a bounded size, validated before it reaches storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageRequest {
    position: PagePosition,
    limit: u32,
    unread_only: bool,
}

impl PageRequest {
    pub const MAX_LIMIT: u32 = 100;

    /// # Errors
    /// Returns `InvalidPage` unless the limit is in 1..=100.
    pub fn new(position: PagePosition, limit: u32) -> Result<Self, Error> {
        if !(1..=Self::MAX_LIMIT).contains(&limit) {
            return Err(Error::InvalidPage);
        }
        Ok(Self {
            position,
            limit,
            unread_only: false,
        })
    }

    /// The newest `limit` conversations.
    ///
    /// # Errors
    /// Returns `InvalidPage` unless the limit is in 1..=100.
    pub fn newest(limit: u32) -> Result<Self, Error> {
        Self::new(PagePosition::Newest, limit)
    }

    /// Lists only conversations with unread mail. The page's `total` then counts only those, and
    /// cursors keep working because they are positions, not counts.
    #[must_use]
    pub fn unread_only(self, unread_only: bool) -> Self {
        Self {
            unread_only,
            ..self
        }
    }

    pub fn limit(self) -> u32 {
        self.limit
    }

    /// Whether only conversations with unread mail are listed.
    pub fn is_unread_only(self) -> bool {
        self.unread_only
    }

    /// The cursor the page follows; `None` for the newest page.
    pub(crate) fn after(self) -> Option<PageCursor> {
        match self.position {
            PagePosition::Newest => None,
            PagePosition::OlderThan(cursor) => Some(cursor),
        }
    }
}
