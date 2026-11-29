use super::{AccountStore, StoreError, WriteTransaction};
use crate::ThreadId;
use crate::attachments::AttachmentId;
use crate::calendar::ThreadInvite;
use crate::mime::{CalendarInvite, InviteTime};

const UTC: &str = "utc";
const WALL: &str = "wall";
const ALL_DAY: &str = "all_day";

pub(super) async fn record(
    transaction: &mut WriteTransaction<'_>,
    message: i64,
    invite: Option<&CalendarInvite>,
) -> Result<(), StoreError> {
    let part = invite.map(|invite| i64::from(invite.part));
    let summary = invite.map_or("", |invite| invite.summary.as_str());
    let location = invite.map_or("", |invite| invite.location.as_str());
    let kind = invite.map_or("", |invite| match invite.time {
        InviteTime::Utc => UTC,
        InviteTime::Wall => WALL,
        InviteTime::AllDay => ALL_DAY,
    });
    let starts_at = invite.map(|invite| invite.starts_at);
    let ends_at = invite.and_then(|invite| invite.ends_at);
    sqlx::query!(
        "UPDATE messages
         SET invite_part = ?, invite_summary = ?, invite_location = ?, invite_time_kind = ?,
             invite_starts_at = ?, invite_ends_at = ?
         WHERE message_id = ?",
        part,
        summary,
        location,
        kind,
        starts_at,
        ends_at,
        message
    )
    .execute(&mut **transaction)
    .await?;
    Ok(())
}

impl AccountStore {
    pub(crate) async fn thread_invite(
        &self,
        thread: ThreadId,
    ) -> Result<Option<ThreadInvite>, StoreError> {
        let thread_id = i64::from(thread.0);
        let row = sqlx::query!(
            r#"SELECT newest.invite_summary AS "summary!", newest.invite_location AS "location!",
                      newest.invite_time_kind AS "kind!", newest.invite_starts_at AS starts_at,
                      newest.invite_ends_at AS ends_at,
                      message_attachments.attachment_id AS "attachment_id!"
               FROM (SELECT message_id, invite_part, invite_summary, invite_location,
                            invite_time_kind, invite_starts_at, invite_ends_at
                     FROM messages WHERE thread_id = ?
                     ORDER BY received_at DESC, message_id DESC LIMIT 1) AS newest
               JOIN message_attachments
                 ON message_attachments.message_id = newest.message_id
                AND message_attachments.part = newest.invite_part"#,
            thread_id
        )
        .fetch_optional(&self.readers)
        .await?;
        Ok(row.and_then(|row| {
            let time = match row.kind.as_str() {
                UTC => InviteTime::Utc,
                WALL => InviteTime::Wall,
                ALL_DAY => InviteTime::AllDay,
                _ => return None,
            };
            Some(ThreadInvite {
                attachment: AttachmentId(row.attachment_id),
                summary: row.summary,
                location: row.location,
                starts_at: row.starts_at?,
                time,
                ends_at: row.ends_at,
            })
        }))
    }
}
