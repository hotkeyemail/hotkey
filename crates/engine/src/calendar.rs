use std::fmt;
use std::time::Duration;

use crate::attachments::AttachmentId;
use crate::mime::{InviteReply, InviteTime};
use crate::outgoing::{Draft, OutgoingEntry};
use crate::{AccountId, Engine, Error, ThreadId, mime};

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

/// How the person answers an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RsvpResponse {
    Accept,
    Tentative,
    Decline,
}

impl RsvpResponse {
    fn participation(self) -> &'static str {
        match self {
            Self::Accept => "ACCEPTED",
            Self::Tentative => "TENTATIVE",
            Self::Decline => "DECLINED",
        }
    }

    fn subject_prefix(self) -> &'static str {
        match self {
            Self::Accept => "Accepted",
            Self::Tentative => "Tentative",
            Self::Decline => "Declined",
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Self::Accept => "accepted",
            Self::Tentative => "tentatively accepted",
            Self::Decline => "declined",
        }
    }
}

fn calendar_reply(reply: &InviteReply, own: &str, response: RsvpResponse, now: i64) -> String {
    [
        "BEGIN:VCALENDAR".to_owned(),
        "PRODID:-//Hotkey//Calendar reply//EN".to_owned(),
        "VERSION:2.0".to_owned(),
        "METHOD:REPLY".to_owned(),
        "BEGIN:VEVENT".to_owned(),
        format!("UID:{}", reply.uid),
        format!("SEQUENCE:{}", reply.sequence),
        format!("DTSTAMP:{}", mime::ical_utc(now)),
        format!("ORGANIZER:mailto:{}", reply.organizer),
        format!(
            "ATTENDEE;PARTSTAT={}:mailto:{own}",
            response.participation()
        ),
        "END:VEVENT".to_owned(),
        "END:VCALENDAR".to_owned(),
        String::new(),
    ]
    .join("\r\n")
}

impl Engine {
    /// Answers the invitation in a conversation: queues a calendar reply (RFC 5546) to its
    /// organizer through the outbox, so it is stored before this returns and can be undone
    /// like any send. An undo puts a plain note to the organizer among the drafts.
    ///
    /// # Errors
    /// `OperationUnavailable` when the conversation offers no reply (see
    /// [`ThreadInvite::can_reply`]); otherwise as [`Engine::send`].
    pub async fn rsvp(
        &self,
        account: AccountId,
        thread: ThreadId,
        response: RsvpResponse,
        undo_window: Duration,
    ) -> Result<OutgoingEntry, Error> {
        let invite = self
            .thread_invite(account, thread)
            .await?
            .filter(|invite| invite.can_reply)
            .ok_or(Error::OperationUnavailable)?;
        let reply = invite.reply.ok_or(Error::OperationUnavailable)?;
        let own = self
            .find_account(account)?
            .account
            .address
            .as_deref()
            .map(str::to_lowercase)
            .ok_or(Error::SendUnavailable)?;
        let calendar = calendar_reply(&reply, &own, response, crate::sync::now_ms());
        let draft = Draft {
            to: reply.organizer.clone(),
            subject: format!("{}: {}", response.subject_prefix(), invite.summary),
            body: format!(
                "{own} has {} the invitation: {}\r\n",
                response.verb(),
                invite.summary
            ),
            ..Draft::default()
        };
        self.send_with(account, &draft, Some(&calendar), undo_window)
            .await
    }
}
