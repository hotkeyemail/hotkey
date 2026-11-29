//! Sending mail: the undo window, refusals, and above all the promise never to
//! send a message twice without the person asking for it.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, SendBehavior, Shape},
    profile,
};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, AccountProfile, Draft, Engine, Error, MessageTarget, OutgoingId, OutgoingState,
    PageRequest, ReplyMode, SyncEvent, SyncFailure, SyncSettings, mime,
};

const ACCOUNT: AccountId = AccountId(1);
const NO_WAIT: Duration = Duration::ZERO;
const LONG_WAIT: Duration = Duration::from_secs(60);

fn settings() -> SyncSettings {
    SyncSettings {
        // Every pass looks again at uncertain mail, so tests need no waiting.
        uncertain_recheck_interval: Duration::ZERO,
        ..SyncSettings::default()
    }
}

async fn pass(engine: &Engine, provider: &Arc<FakeProvider>) -> Result<(), SyncFailure> {
    engine.synchronize_once(ACCOUNT, provider, settings()).await
}

async fn setup() -> Result<(TestEngine, Arc<FakeProvider>), Box<dyn std::error::Error>> {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.enable_sending();
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    pass(&test.engine, &provider).await?;
    Ok((test, provider))
}

fn draft() -> Draft {
    Draft {
        to: "Ana Silva <ana@example.test>".into(),
        subject: "Plans".into(),
        body: "See you at noon.".into(),
        ..Draft::default()
    }
}

async fn state_of(engine: &Engine, id: OutgoingId) -> Result<Option<OutgoingState>, Error> {
    Ok(engine
        .outgoing(ACCOUNT)
        .await?
        .into_iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.state))
}

#[tokio::test]
async fn a_message_waits_out_its_undo_window_then_is_sent() -> TestResult {
    let (test, provider) = setup().await?;
    let waiting = test.engine.send(ACCOUNT, &draft(), LONG_WAIT).await?;

    pass(&test.engine, &provider).await?;
    assert!(
        provider.send_attempts().is_empty(),
        "still inside the window"
    );
    assert_eq!(
        state_of(&test.engine, waiting.id).await?,
        Some(OutgoingState::Scheduled)
    );

    let due = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 1);
    assert_eq!(
        state_of(&test.engine, due.id).await?,
        Some(OutgoingState::Sent)
    );
    assert_eq!(
        state_of(&test.engine, waiting.id).await?,
        Some(OutgoingState::Scheduled)
    );
    Ok(())
}

#[tokio::test]
async fn undoing_inside_the_window_sends_nothing_and_returns_the_draft() -> TestResult {
    let (test, provider) = setup().await?;
    let written = draft();
    let entry = test.engine.send(ACCOUNT, &written, LONG_WAIT).await?;
    assert!(entry.can_undo());

    let given_back = test.engine.cancel_send(ACCOUNT, entry.id).await?;
    assert!(given_back.draft == written);
    // The text is back among the drafts, so it survives the app quitting.
    assert!(test.engine.draft(ACCOUNT, given_back.id).await? == written);
    pass(&test.engine, &provider).await?;
    assert!(provider.send_attempts().is_empty());
    assert!(test.engine.outgoing(ACCOUNT).await?.is_empty());
    assert_eq!(
        test.engine.cancel_send(ACCOUNT, entry.id).await.err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_message_cannot_be_undone_once_delivery_has_started() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::FailBeforeDelivery]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    assert!(pass(&test.engine, &provider).await.is_err());
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sending)
    );
    assert_eq!(
        test.engine.cancel_send(ACCOUNT, entry.id).await.err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_refused_message_fails_and_can_be_edited_or_sent_again() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::Refuse]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Failed)
    );

    // A refusal is not retried by itself, and waits for the person.
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 1);
    let attention = test.engine.needs_attention(ACCOUNT).await?;
    assert_eq!((attention.failed_messages, attention.total()), (1, 1));

    test.engine.send_again(ACCOUNT, entry.id).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 2);
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}

#[tokio::test]
async fn discarding_a_refused_message_returns_its_draft() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::Refuse]);
    let written = draft();
    let entry = test.engine.send(ACCOUNT, &written, NO_WAIT).await?;
    pass(&test.engine, &provider).await?;

    let given_back = test.engine.discard_outgoing(ACCOUNT, entry.id).await?;
    assert!(given_back.draft == written);
    assert!(test.engine.outgoing(ACCOUNT).await?.is_empty());
    assert_eq!(
        test.engine.discard_outgoing(ACCOUNT, entry.id).await.err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_lost_reply_after_delivery_is_found_in_sent_mail_not_sent_again() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::DeliverThenLoseReply]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    assert!(pass(&test.engine, &provider).await.is_err());
    pass(&test.engine, &provider).await?;
    assert_eq!(
        provider.send_attempts().len(),
        1,
        "never sent a second time"
    );
    assert_eq!(provider.delivered().len(), 1);
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}

#[tokio::test]
async fn a_restart_during_an_attempt_verifies_instead_of_sending_again() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::DeliverThenLoseReply]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    assert!(pass(&test.engine, &provider).await.is_err());

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    assert_eq!(
        state_of(&reopened, entry.id).await?,
        Some(OutgoingState::Sending)
    );
    pass(&reopened, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 1);
    assert_eq!(
        state_of(&reopened, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}

#[tokio::test]
async fn a_message_that_may_not_have_gone_out_is_uncertain_and_never_resent() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::FailBeforeDelivery]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    assert!(pass(&test.engine, &provider).await.is_err());
    pass(&test.engine, &provider).await?;
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Uncertain)
    );
    assert_eq!(
        test.engine
            .needs_attention(ACCOUNT)
            .await?
            .uncertain_messages,
        1
    );
    // Further passes look again but never send again.
    pass(&test.engine, &provider).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 1);
    assert!(provider.lookup_count() >= 3);

    // Only the person can choose to risk a duplicate.
    let listed = test.engine.outgoing(ACCOUNT).await?;
    assert!(listed[0].can_send_again());
    test.engine.send_again(ACCOUNT, entry.id).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.send_attempts().len(), 2);
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}

#[tokio::test]
async fn an_uncertain_message_that_appears_later_becomes_sent() -> TestResult {
    let (test, provider) = setup().await?;
    // The provider accepts the message, loses the reply, and its search lags.
    provider.script_sends(&[SendBehavior::DeliverThenLoseReply]);
    provider.lag_sent_lookups(1);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    assert!(pass(&test.engine, &provider).await.is_err());
    // The first lookup finds nothing, so the message is uncertain; the re-check
    // (in this pass or the next) finds it. Never sent a second time.
    pass(&test.engine, &provider).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    assert!(provider.lookup_count() >= 2);
    assert_eq!(provider.send_attempts().len(), 1);
    Ok(())
}

#[tokio::test]
async fn the_person_can_say_an_uncertain_message_went_out() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::FailBeforeDelivery]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    assert!(pass(&test.engine, &provider).await.is_err());
    pass(&test.engine, &provider).await?;

    test.engine.mark_sent(ACCOUNT, entry.id).await?;
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    assert_eq!(
        test.engine.mark_sent(ACCOUNT, entry.id).await.err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_provider_that_is_not_ready_keeps_the_message_for_later() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::NotSent]);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    // The pass fails so the worker backs off, but nothing is in doubt.
    assert!(pass(&test.engine, &provider).await.is_err());
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Scheduled)
    );
    pass(&test.engine, &provider).await?;
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    assert_eq!(provider.delivered().len(), 1);
    Ok(())
}

#[tokio::test]
async fn nothing_new_is_sent_while_an_earlier_attempt_is_unresolved() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::FailBeforeDelivery]);
    let first = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    assert!(pass(&test.engine, &provider).await.is_err());
    let second = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    // The lookup for the first fails, so the second must wait for it.
    provider.fail_next_request(hotkey_engine::provider::ProviderError::Temporary);
    assert!(pass(&test.engine, &provider).await.is_err());
    assert_eq!(provider.send_attempts().len(), 1);
    assert_eq!(
        state_of(&test.engine, second.id).await?,
        Some(OutgoingState::Scheduled)
    );

    pass(&test.engine, &provider).await?;
    assert_eq!(
        state_of(&test.engine, first.id).await?,
        Some(OutgoingState::Uncertain)
    );
    assert_eq!(
        state_of(&test.engine, second.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}

#[tokio::test]
async fn a_provider_that_cannot_send_leaves_the_message_queued() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    pass(&test.engine, &provider).await?;
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;

    pass(&test.engine, &provider).await?;
    assert!(provider.send_attempts().is_empty());
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Scheduled)
    );
    Ok(())
}

#[tokio::test]
async fn recipients_and_size_are_validated_before_anything_is_queued() -> TestResult {
    let (test, _provider) = setup().await?;
    let with = |change: fn(&mut Draft)| {
        let mut changed = draft();
        change(&mut changed);
        changed
    };
    let rejected = [
        (with(|d| d.to = String::new()), Error::InvalidRecipients),
        (
            with(|d| d.to = "not an address".into()),
            Error::InvalidRecipients,
        ),
        (
            with(|d| d.cc = "a@b.test, broken".into()),
            Error::InvalidRecipients,
        ),
        (
            with(|d| d.body = "x".repeat(2 * 1024 * 1024)),
            Error::MessageTooLarge,
        ),
    ];
    for (bad, expected) in rejected {
        assert_eq!(
            test.engine.send(ACCOUNT, &bad, NO_WAIT).await.err(),
            Some(expected)
        );
    }
    // A message with only a hidden recipient is still addressed to someone.
    let hidden = with(|d| {
        d.to = String::new();
        d.bcc = "quiet@example.test".into();
    });
    test.engine.send(ACCOUNT, &hidden, LONG_WAIT).await?;
    assert_eq!(test.engine.outgoing(ACCOUNT).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn an_account_without_an_address_cannot_send() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new();
    test.engine
        .open_account(
            ACCOUNT,
            AccountProfile {
                address: None,
                ..profile("Test", provider.capabilities())
            },
        )
        .await?;
    assert_eq!(
        test.engine.send(ACCOUNT, &draft(), NO_WAIT).await.err(),
        Some(Error::SendUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn a_reply_is_threaded_under_the_message_it_answers() -> TestResult {
    let (test, provider) = setup().await?;
    provider.deliver("original", "Lunch?", 10);
    pass(&test.engine, &provider).await?;
    let original = test
        .engine
        .inbox(ACCOUNT, PageRequest::newest(1)?)
        .await?
        .messages[0]
        .id;

    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: original,
    };
    let mut reply = test.engine.draft_reply(target, ReplyMode::Reply).await?;
    assert_eq!(reply.subject, "Re: Lunch?");
    assert_eq!(reply.to, "Fixture Sender <sender@example.test>");
    assert_eq!(reply.in_reply_to, Some(original));
    reply.body = "Sounds good.".into();

    test.engine.send(ACCOUNT, &reply, NO_WAIT).await?;
    pass(&test.engine, &provider).await?;
    let sent = mime::parse(&provider.send_attempts()[0]);
    assert_eq!(sent.references, ["original@example.test"]);
    assert_eq!(sent.subject, "Re: Lunch?");
    Ok(())
}

#[tokio::test]
async fn replying_to_everyone_leaves_out_the_account_itself() -> TestResult {
    let (test, _provider) = setup().await?;
    let raw = "From: Ana <ana@example.test>\r\n\
               To: Me <me@example.test>, Ben <ben@example.test>\r\n\
               Cc: Cy <cy@example.test>, ANA@example.test\r\n\
               Subject: Plans\r\n\
               Message-ID: <plans@example.test>\r\n\
               \r\n\
               Hello.\r\n";
    let parsed = mime::parse(raw.as_bytes());
    let inbox = test.engine.mailboxes(ACCOUNT).await?;
    assert!(!inbox.is_empty());
    let ids = test
        .engine
        .add_messages(
            ACCOUNT,
            &[hotkey_engine::NewMessage {
                received_at: 5,
                sender: parsed.sender.clone(),
                subject: parsed.subject.clone(),
                body: parsed.body.clone(),
                unread: true,
                mailboxes: vec![inbox[0].id],
                provider_thread: None,
                location: None,
                rfc_message_id: parsed.message_id.clone(),
                reply_headers: hotkey_engine::ReplyHeaders {
                    reply_to: parsed.reply_to.clone(),
                    recipients: parsed.recipients.clone(),
                    to: parsed.to.clone(),
                    cc: parsed.cc.clone(),
                    references: parsed.references.clone(),
                    unsubscribe: parsed.unsubscribe.clone(),
                },
            }],
        )
        .await?;
    let target = MessageTarget {
        account_id: ACCOUNT,
        message_id: ids[0],
    };

    let everyone = test.engine.draft_reply(target, ReplyMode::All).await?;
    assert_eq!(everyone.to, "Ana <ana@example.test>");
    assert_eq!(everyone.cc, "Ben <ben@example.test>, Cy <cy@example.test>");
    let one = test.engine.draft_reply(target, ReplyMode::Reply).await?;
    assert_eq!(one.to, "Ana <ana@example.test>");
    assert!(one.cc.is_empty());
    let forward = test.engine.draft_reply(target, ReplyMode::Forward).await?;
    assert_eq!(forward.subject, "Fwd: Plans");
    assert!(forward.to.is_empty());
    assert!(forward.in_reply_to.is_none());
    assert!(forward.body.contains("Hello."));
    Ok(())
}

#[tokio::test]
async fn unsent_mail_is_counted_for_the_removal_warning() -> TestResult {
    let (test, _provider) = setup().await?;
    assert_eq!(test.engine.unsent_work(ACCOUNT).await?.unsent_messages, 0);
    test.engine.send(ACCOUNT, &draft(), LONG_WAIT).await?;
    assert_eq!(test.engine.unsent_work(ACCOUNT).await?.unsent_messages, 1);
    Ok(())
}

#[tokio::test]
async fn the_worker_sends_when_the_window_ends_without_waiting_for_the_next_poll() -> TestResult {
    let (test, provider) = setup().await?;
    let hour_between_polls = SyncSettings {
        poll_interval: Duration::from_secs(3600),
        ..settings()
    };
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            hour_between_polls,
            Arc::new(|_, _: SyncEvent| {}),
        )
        .await?;
    test.engine
        .send(ACCOUNT, &draft(), Duration::from_millis(300))
        .await?;

    tokio::time::timeout(Duration::from_secs(10), async {
        while provider.delivered().is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await?;
    assert_eq!(provider.send_attempts().len(), 1);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn repeated_restarts_and_delayed_sent_visibility_never_resend() -> TestResult {
    let (test, provider) = setup().await?;
    provider.script_sends(&[SendBehavior::DeliverThenLoseReply]);
    provider.lag_sent_lookups(3);
    let entry = test.engine.send(ACCOUNT, &draft(), NO_WAIT).await?;
    assert!(pass(&test.engine, &provider).await.is_err());
    for _ in 0..5 {
        let reopened = Engine::new(test.accounts_directory.clone());
        reopened
            .open_account(ACCOUNT, profile("Test", provider.capabilities()))
            .await?;
        pass(&reopened, &provider).await?;
        assert_eq!(provider.send_attempts().len(), 1);
        assert_eq!(provider.delivered().len(), 1);
    }
    assert_eq!(
        state_of(&test.engine, entry.id).await?,
        Some(OutgoingState::Sent)
    );
    Ok(())
}
