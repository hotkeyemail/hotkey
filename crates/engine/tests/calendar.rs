mod common;

use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, profile};
use hotkey_engine::mime::InviteTime;
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{AccountId, Engine, Error, PageRequest, RsvpResponse, SyncSettings, ThreadId};

const ACCOUNT: AccountId = AccountId(1);

fn mail(method: &str, attendee: &str) -> Vec<u8> {
    format!(
        "From: host@example.test\r\nSubject: Invitation: Team sync\r\nMIME-Version: 1.0\r\n\
         Content-Type: multipart/alternative; boundary=\"b\"\r\n\r\n\
         --b\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nYou are invited.\r\n\
         --b\r\nContent-Type: text/calendar; charset=utf-8; method={method}\r\n\r\n\
         BEGIN:VCALENDAR\r\nVERSION:2.0\r\nMETHOD:{method}\r\nBEGIN:VEVENT\r\n\
         SUMMARY:Team sync\r\nLOCATION:Room 4\r\nDTSTART:20261203T150000Z\r\n\
         DTEND:20261203T153000Z\r\nUID:u-1@example.test\r\n\
         ORGANIZER:mailto:host@example.test\r\n{attendee}END:VEVENT\r\nEND:VCALENDAR\r\n\
         --b--\r\n"
    )
    .into_bytes()
}

async fn synced(
    raw: Vec<u8>,
) -> Result<(TestEngine, ThreadId, Arc<FakeProvider>), Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_sending();
    provider.deliver("invite", "Invitation: Team sync", 10);
    provider.set_raw("invite", raw);
    test.engine
        .open_account(ACCOUNT, profile("Calendar", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let id = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(10)?)
        .await?
        .messages[0]
        .id;
    let thread = test.engine.message(ACCOUNT, id).await?.thread_id;
    Ok((test, thread, provider))
}

#[tokio::test]
async fn an_invitation_part_is_recorded_with_the_attachment_that_opens_it() -> TestResult {
    let (test, thread, _) = synced(mail("REQUEST", "ATTENDEE:mailto:Me@Example.test\r\n")).await?;
    let invite = test
        .engine
        .thread_invite(ACCOUNT, thread)
        .await?
        .expect("an invitation");

    assert_eq!(invite.summary, "Team sync");
    assert_eq!(invite.location, "Room 4");
    assert_eq!(invite.time, InviteTime::Utc);
    assert_eq!(invite.starts_at, 1_796_310_000_000);
    assert_eq!(invite.ends_at, Some(1_796_311_800_000));
    assert!(invite.can_reply);

    let id = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(10)?)
        .await?
        .messages[0]
        .id;
    let attachments = test.engine.attachments(ACCOUNT, id).await?;
    let held = attachments
        .iter()
        .find(|attachment| attachment.id == invite.attachment)
        .expect("the invitation's attachment");
    assert_eq!(held.file_name, "invite.ics");
    assert_eq!(held.content_type, "text/calendar");

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(
            ACCOUNT,
            profile(
                "Calendar",
                Arc::new(FakeProvider::new(Shape::Labels)).capabilities(),
            ),
        )
        .await?;
    assert_eq!(reopened.thread_invite(ACCOUNT, thread).await?, Some(invite));
    Ok(())
}

#[tokio::test]
async fn a_cancellation_and_a_message_without_an_invitation_offer_none() -> TestResult {
    let (test, thread, _) = synced(mail("CANCEL", "")).await?;
    assert_eq!(test.engine.thread_invite(ACCOUNT, thread).await?, None);

    let (test, thread, _) =
        synced(b"From: a@example.test\r\nSubject: Hello\r\n\r\nNo invitation here.\r\n".to_vec())
            .await?;
    assert_eq!(test.engine.thread_invite(ACCOUNT, thread).await?, None);
    assert_eq!(
        test.engine.thread_invite(ACCOUNT, ThreadId(9_999)).await?,
        None
    );
    Ok(())
}

#[tokio::test]
async fn a_reply_is_offered_only_to_an_invited_address() -> TestResult {
    let (test, thread, _) =
        synced(mail("REQUEST", "ATTENDEE:mailto:other@example.test\r\n")).await?;
    let invite = test
        .engine
        .thread_invite(ACCOUNT, thread)
        .await?
        .expect("an invitation");
    assert!(!invite.can_reply);

    let (test, thread, _) = synced(mail("PUBLISH", "ATTENDEE:mailto:me@example.test\r\n")).await?;
    let invite = test
        .engine
        .thread_invite(ACCOUNT, thread)
        .await?
        .expect("an invitation");
    assert!(!invite.can_reply);
    Ok(())
}

#[tokio::test]
async fn an_answer_is_queued_to_the_organizer_as_a_calendar_reply() -> TestResult {
    let (test, thread, provider) =
        synced(mail("REQUEST", "ATTENDEE:mailto:me@example.test\r\n")).await?;
    let queued = test
        .engine
        .rsvp(ACCOUNT, thread, RsvpResponse::Accept, Duration::ZERO)
        .await?;
    assert_eq!(queued.subject, "Accepted: Team sync");
    assert_eq!(queued.recipients, "host@example.test");

    test.engine
        .synchronize_once(ACCOUNT, &provider, SyncSettings::default())
        .await?;
    let sent = provider.send_attempts();
    assert_eq!(sent.len(), 1);
    let raw = String::from_utf8_lossy(&sent[0]);
    assert!(raw.contains("multipart/alternative"));
    assert!(raw.contains("text/calendar; method=REPLY"));
    assert!(raw.contains("UID:u-1@example.test"));
    assert!(raw.contains("PARTSTAT=3DACCEPTED:mailto:me@example.test"));
    assert!(raw.contains("ORGANIZER:mailto:host@example.test"));
    Ok(())
}

#[tokio::test]
async fn an_invitation_that_cannot_be_answered_queues_nothing() -> TestResult {
    let (test, thread, provider) =
        synced(mail("REQUEST", "ATTENDEE:mailto:other@example.test\r\n")).await?;
    let refused = test
        .engine
        .rsvp(ACCOUNT, thread, RsvpResponse::Decline, Duration::ZERO)
        .await;
    assert!(matches!(refused, Err(Error::OperationUnavailable)));
    assert!(test.engine.outgoing(ACCOUNT).await?.is_empty());
    assert!(provider.send_attempts().is_empty());
    Ok(())
}
