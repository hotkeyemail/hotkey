//! Temporary previews only. Nothing in this module acknowledges a durable save.
use std::collections::BTreeSet;

use crate::{AccountId, Engine, Error, MessageId};

/// A message identity is meaningful only alongside its account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MessageTarget {
    pub account_id: AccountId,
    pub message_id: MessageId,
}

/// Unsaved composer content. Avoid Debug to keep mail content out of diagnostics.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct DraftPreview {
    pub account_id: Option<AccountId>,
    pub to: String,
    pub subject: String,
    pub body: String,
}

impl DraftPreview {
    pub const MAX_HEADER_BYTES: usize = 16 * 1024;
    pub const MAX_BODY_BYTES: usize = 1024 * 1024;

    fn is_empty(&self) -> bool {
        self.to.is_empty() && self.subject.is_empty() && self.body.is_empty()
    }

    fn validate(&self) -> Result<(), Error> {
        if self.to.len() > Self::MAX_HEADER_BYTES
            || self.subject.len() > Self::MAX_HEADER_BYTES
            || self.body.len() > Self::MAX_BODY_BYTES
        {
            return Err(Error::PreviewTooLarge);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyMode {
    Reply,
    All,
    Forward,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct SessionPreview {
    pub stars: Vec<MessageTarget>,
    pub draft: DraftPreview,
}

#[derive(Default)]
pub(crate) struct Session {
    stars: BTreeSet<MessageTarget>,
    draft: DraftPreview,
}

impl Session {
    const MAX_STARS: usize = 4096;

    fn snapshot(&self) -> SessionPreview {
        SessionPreview {
            stars: self.stars.iter().copied().collect(),
            draft: self.draft.clone(),
        }
    }
}

impl Engine {
    /// # Errors
    /// Returns `SessionUnavailable` if another preview operation is in progress.
    pub fn session(&self) -> Result<SessionPreview, Error> {
        let session = self
            .session
            .try_lock()
            .map_err(|_| Error::SessionUnavailable)?;
        Ok(session.snapshot())
    }

    /// Toggles a validated target for this process only.
    ///
    /// # Errors
    /// Returns mailbox lookup failures, `PreviewTooLarge` at the star bound,
    /// or `SessionUnavailable` if another preview operation is in progress.
    pub fn toggle_star(&self, target: MessageTarget) -> Result<SessionPreview, Error> {
        self.message(target.account_id, target.message_id)?;
        let mut session = self
            .session
            .try_lock()
            .map_err(|_| Error::SessionUnavailable)?;
        if !session.stars.remove(&target) {
            if session.stars.len() == Session::MAX_STARS {
                return Err(Error::PreviewTooLarge);
            }
            session.stars.insert(target);
        }
        Ok(session.snapshot())
    }

    /// Replaces only the temporary draft. This does not persist any content.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `PreviewTooLarge`, or `SessionUnavailable`.
    pub fn update_draft(&self, draft: DraftPreview) -> Result<SessionPreview, Error> {
        draft.validate()?;
        if let Some(account) = draft.account_id
            && !self.accounts.contains_key(&account)
        {
            return Err(Error::UnknownAccount);
        }
        let mut session = self
            .session
            .try_lock()
            .map_err(|_| Error::SessionUnavailable)?;
        session.draft = draft;
        Ok(session.snapshot())
    }

    /// # Errors
    /// Returns `SessionUnavailable` if another preview operation is in progress.
    pub fn discard_draft(&self) -> Result<SessionPreview, Error> {
        let mut session = self
            .session
            .try_lock()
            .map_err(|_| Error::SessionUnavailable)?;
        session.draft = DraftPreview::default();
        Ok(session.snapshot())
    }

    /// Prepares a subject only when the composer is empty. Display names never
    /// become recipient addresses; the current message model has no address field.
    ///
    /// # Errors
    /// Returns mailbox lookup failures, `PreviewTooLarge`, or `SessionUnavailable`.
    pub fn prepare_reply(
        &self,
        target: MessageTarget,
        mode: ReplyMode,
    ) -> Result<SessionPreview, Error> {
        let message = self.message(target.account_id, target.message_id)?;
        let mut session = self
            .session
            .try_lock()
            .map_err(|_| Error::SessionUnavailable)?;
        if session.draft.is_empty() {
            let prefix = match mode {
                ReplyMode::Reply | ReplyMode::All => "Re",
                ReplyMode::Forward => "Fwd",
            };
            let draft = DraftPreview {
                account_id: Some(target.account_id),
                subject: format!("{prefix}: {}", message.subject),
                ..DraftPreview::default()
            };
            draft.validate()?;
            session.draft = draft;
        }
        Ok(session.snapshot())
    }
}
