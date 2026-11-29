use std::fmt;

use crate::attachments::AttachmentId;
use crate::mime::{InviteReply, InviteTime};
use crate::{AccountId, Engine, Error, ThreadId};

/// The calendar invitation in a conversation's newest message, with the attachment that
/// holds it. Message content: `Debug` names nothing of the event.
#[derive(Clone, PartialEq, Eq)]
pub struct ThreadInvite {
    pub attachment: AttachmentId,
    pub summary: String,
    pub location: String,
    pub starts_at: i64,
    pub time: InviteTime,
    pub ends_at: Option<i64>,
    /// The account's address is among the invited and the organizer can be answered.
    pub can_reply: bool,
    pub(crate) reply: Option<InviteReply>,
}

impl fmt::Debug for ThreadInvite {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ThreadInvite")
            .finish_non_exhaustive()
    }
}

impl Engine {
    /// The invitation the newest message of a conversation carries. A message whose body has
    /// not downloaded, that was stored before invitations were read, or whose invitation is a
    /// cancellation or a reply offers none.
    ///
    /// # Errors
    /// Returns `UnknownAccount`, `ReadUnavailable` or `SourceUnavailable`.
    pub async fn thread_invite(
        &self,
        account: AccountId,
        thread: ThreadId,
    ) -> Result<Option<ThreadInvite>, Error> {
        let store = self.readable(account)?;
        let own = self
            .find_account(account)?
            .account
            .address
            .as_deref()
            .map(str::to_lowercase);
        let invite = store.thread_invite(thread).await?;
        Ok(invite.map(|mut invite| {
            invite.can_reply = invite.reply.as_ref().is_some_and(|reply| {
                own.as_ref()
                    .is_some_and(|own| reply.attendees.iter().any(|attendee| attendee == own))
            });
            invite
        }))
    }
}
