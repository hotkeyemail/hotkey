//! Drafts: saved locally first, then kept in step with the provider without ever
//! losing an edit from either side.
mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    TestEngine, TestResult,
    fake_provider::{FakeProvider, Shape},
    profile,
};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Draft, DraftId, Engine, Error, SyncEvent, SyncFailure, SyncSettings, mime,
};

const ACCOUNT: AccountId = AccountId(1);

fn settings() -> SyncSettings {
    SyncSettings {
        // Drafts are due as soon as they are saved, so tests need no waiting.
        draft_push_delay: Duration::ZERO,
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
    provider.enable_drafts();
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    pass(&test.engine, &provider).await?;
    Ok((test, provider))
}

fn draft(subject: &str, body: &str) -> Draft {
    Draft {
        to: "Ana Silva <ana@example.test>".into(),
        subject: subject.into(),
        body: body.into(),
        ..Draft::default()
    }
}

/// A draft as another client would have stored it.
fn foreign_raw(subject: &str, body: &str, message_id: &str) -> Vec<u8> {
    format!(
        "From: Me <me@example.test>\r\n\
         To: Ben <ben@example.test>\r\n\
         Subject: {subject}\r\n\
         Message-ID: <{message_id}@elsewhere.test>\r\n\
         \r\n\
         {body}\r\n"
    )
    .into_bytes()
}

async fn subjects(engine: &Engine) -> Result<Vec<String>, Error> {
    let mut subjects: Vec<String> = engine
        .drafts(ACCOUNT)
        .await?
        .into_iter()
        .map(|entry| entry.subject)
        .collect();
    subjects.sort();
    Ok(subjects)
}

async fn body_of(engine: &Engine, id: DraftId) -> Result<String, Error> {
    Ok(engine.draft(ACCOUNT, id).await?.body)
}

#[tokio::test]
async fn a_saved_draft_survives_a_restart_before_it_reaches_the_provider() -> TestResult {
    let (test, provider) = setup().await?;
    let written = draft("Plans", "See you at noon.");
    let id = test.engine.save_draft(ACCOUNT, None, &written).await?;

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    assert!(reopened.draft(ACCOUNT, id).await? == written);
    let listed = reopened.drafts(ACCOUNT).await?;
    assert_eq!(listed.len(), 1);
    assert!(!listed[0].on_provider);
    Ok(())
}

#[tokio::test]
async fn edits_reach_the_provider_as_one_draft_that_is_replaced() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "First"))
        .await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.remote_drafts().len(), 1);
    assert!(test.engine.drafts(ACCOUNT).await?[0].on_provider);

    test.engine
        .save_draft(ACCOUNT, Some(id), &draft("Plans", "Second"))
        .await?;
    assert!(!test.engine.drafts(ACCOUNT).await?[0].on_provider);
    pass(&test.engine, &provider).await?;
    let remote = provider.remote_drafts();
    assert_eq!(remote.len(), 1, "replaced, not duplicated");
    assert!(mime::parse(&remote[0].1).body.contains("Second"));
    assert_eq!(provider.draft_saves(), 2);

    // Nothing changed, so nothing is pushed.
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.draft_saves(), 2);
    Ok(())
}

#[tokio::test]
async fn a_draft_still_being_typed_can_be_saved_and_is_pushed_as_far_as_it_reads() -> TestResult {
    let (test, provider) = setup().await?;
    let half_written = Draft {
        to: "ana@".into(),
        subject: "Plans".into(),
        body: "Hello".into(),
        ..Draft::default()
    };
    let id = test.engine.save_draft(ACCOUNT, None, &half_written).await?;
    pass(&test.engine, &provider).await?;

    let pushed = mime::parse(&provider.remote_drafts()[0].1);
    assert!(pushed.to.is_empty());
    assert_eq!(pushed.subject, "Plans");
    // What the person typed is untouched locally.
    assert_eq!(test.engine.draft(ACCOUNT, id).await?.to, "ana@");
    Ok(())
}

#[tokio::test]
async fn drafts_are_not_pushed_while_they_are_still_being_edited() -> TestResult {
    let (test, provider) = setup().await?;
    test.engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Typing"))
        .await?;
    let patient = SyncSettings {
        draft_push_delay: Duration::from_secs(3600),
        ..settings()
    };
    test.engine
        .synchronize_once(ACCOUNT, &provider, patient)
        .await?;
    assert!(provider.remote_drafts().is_empty());
    Ok(())
}

#[tokio::test]
async fn an_edit_made_elsewhere_replaces_an_untouched_local_draft() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Mine"))
        .await?;
    pass(&test.engine, &provider).await?;
    let reference = provider.remote_drafts()[0].0.clone();

    provider.edit_remote_draft(&reference, &foreign_raw("Plans", "Theirs", "x1"));
    pass(&test.engine, &provider).await?;
    assert!(body_of(&test.engine, id).await?.contains("Theirs"));
    assert_eq!(test.engine.drafts(ACCOUNT).await?.len(), 1);
    assert_eq!(provider.draft_saves(), 1, "nothing pushed back");
    Ok(())
}

#[tokio::test]
async fn when_both_sides_were_edited_both_drafts_are_kept() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Original"))
        .await?;
    pass(&test.engine, &provider).await?;
    let reference = provider.remote_drafts()[0].0.clone();

    // Edited here, and edited elsewhere before this edit was pushed.
    test.engine
        .save_draft(ACCOUNT, Some(id), &draft("Plans", "Local edit"))
        .await?;
    provider.edit_remote_draft(&reference, &foreign_raw("Plans", "Remote edit", "x2"));
    pass(&test.engine, &provider).await?;

    assert_eq!(test.engine.drafts(ACCOUNT).await?.len(), 2);
    assert!(body_of(&test.engine, id).await?.contains("Local edit"));
    let remote_texts: Vec<String> = provider
        .remote_drafts()
        .iter()
        .map(|(_, raw)| mime::parse(raw).body)
        .collect();
    assert_eq!(
        remote_texts.len(),
        2,
        "each version has its own provider draft"
    );
    assert!(remote_texts.iter().any(|text| text.contains("Local edit")));
    assert!(remote_texts.iter().any(|text| text.contains("Remote edit")));

    // And it settles: further passes change nothing.
    let saves = provider.draft_saves();
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.draft_saves(), saves);
    assert_eq!(test.engine.drafts(ACCOUNT).await?.len(), 2);
    Ok(())
}

#[tokio::test]
async fn a_draft_deleted_elsewhere_is_removed_unless_it_holds_unpushed_edits() -> TestResult {
    let (test, provider) = setup().await?;
    let untouched = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Untouched", "a"))
        .await?;
    let edited = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Edited", "b"))
        .await?;
    pass(&test.engine, &provider).await?;
    test.engine
        .save_draft(ACCOUNT, Some(edited), &draft("Edited", "b, then more"))
        .await?;
    for (reference, _) in provider.remote_drafts() {
        provider.remove_remote_draft(&reference);
    }
    // Stop the edit from being pushed in this pass, as if it were still being typed.
    let patient = SyncSettings {
        draft_push_delay: Duration::from_secs(3600),
        ..settings()
    };
    test.engine
        .synchronize_once(ACCOUNT, &provider, patient)
        .await?;

    assert!(test.engine.draft(ACCOUNT, untouched).await.is_err());
    assert!(body_of(&test.engine, edited).await?.contains("more"));

    // Its edits are not lost: it comes back to the provider as a new draft.
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.remote_drafts().len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_draft_created_elsewhere_is_imported_once_and_stays_editable() -> TestResult {
    let (test, provider) = setup().await?;
    let reference = provider.put_remote_draft(&foreign_raw("From the phone", "Typed away", "p1"));
    pass(&test.engine, &provider).await?;
    pass(&test.engine, &provider).await?;

    let listed = test.engine.drafts(ACCOUNT).await?;
    assert_eq!(listed.len(), 1, "imported once");
    assert_eq!(listed[0].subject, "From the phone");
    assert!(listed[0].on_provider);
    let imported = test.engine.draft(ACCOUNT, listed[0].id).await?;
    assert_eq!(imported.to, "Ben <ben@example.test>");
    assert!(imported.body.contains("Typed away"));

    test.engine
        .save_draft(
            ACCOUNT,
            Some(listed[0].id),
            &Draft {
                body: "Edited here".into(),
                ..imported
            },
        )
        .await?;
    pass(&test.engine, &provider).await?;
    let remote = provider.remote_drafts();
    assert_eq!(remote.len(), 1);
    assert_eq!(
        remote[0].0, reference,
        "the same provider draft is replaced"
    );
    assert!(mime::parse(&remote[0].1).body.contains("Edited here"));
    Ok(())
}

#[tokio::test]
async fn discarding_a_draft_deletes_the_providers_copy_and_it_stays_gone() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "x"))
        .await?;
    pass(&test.engine, &provider).await?;
    test.engine.discard_draft_by_id(ACCOUNT, id).await?;
    assert!(test.engine.drafts(ACCOUNT).await?.is_empty());

    pass(&test.engine, &provider).await?;
    assert!(provider.remote_drafts().is_empty());
    pass(&test.engine, &provider).await?;
    assert!(
        test.engine.drafts(ACCOUNT).await?.is_empty(),
        "not imported back"
    );
    assert_eq!(
        test.engine.discard_draft_by_id(ACCOUNT, id).await.err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn sending_a_draft_moves_it_to_outgoing_and_deletes_the_providers_copy() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Sending this"))
        .await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.remote_drafts().len(), 1);

    let entry = test.engine.send_draft(ACCOUNT, id, Duration::ZERO).await?;
    assert!(test.engine.drafts(ACCOUNT).await?.is_empty());
    assert_eq!(test.engine.outgoing(ACCOUNT).await?.len(), 1);
    assert_eq!(entry.subject, "Plans");

    // While the message is on its way the provider's copy is not imported back.
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.delivered().len(), 1);
    assert!(provider.remote_drafts().is_empty(), "deleted once sent");
    pass(&test.engine, &provider).await?;
    assert!(test.engine.drafts(ACCOUNT).await?.is_empty());
    assert_eq!(
        test.engine
            .send_draft(ACCOUNT, id, Duration::ZERO)
            .await
            .err(),
        Some(Error::OperationUnavailable)
    );
    Ok(())
}

#[tokio::test]
async fn undoing_a_send_restores_the_draft_with_its_provider_copy() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Changed my mind"))
        .await?;
    pass(&test.engine, &provider).await?;
    let provider_copy = provider.remote_drafts()[0].0.clone();

    let entry = test
        .engine
        .send_draft(ACCOUNT, id, Duration::from_secs(60))
        .await?;
    // The provider's copy must not be imported while the message waits.
    pass(&test.engine, &provider).await?;
    assert!(test.engine.drafts(ACCOUNT).await?.is_empty());

    let restored = test.engine.cancel_send(ACCOUNT, entry.id).await?;
    assert!(restored.draft.body.contains("Changed my mind"));
    pass(&test.engine, &provider).await?;
    pass(&test.engine, &provider).await?;
    let listed = test.engine.drafts(ACCOUNT).await?;
    assert_eq!(listed.len(), 1, "no duplicate");
    assert!(
        listed[0].on_provider,
        "still in step with its provider copy"
    );
    let remote = provider.remote_drafts();
    assert_eq!(remote.len(), 1);
    assert_eq!(remote[0].0, provider_copy);
    assert!(provider.deleted_drafts().is_empty());
    assert!(provider.delivered().is_empty());
    Ok(())
}

#[tokio::test]
async fn a_message_written_without_a_draft_comes_back_as_one_on_undo() -> TestResult {
    let (test, provider) = setup().await?;
    let entry = test
        .engine
        .send(ACCOUNT, &draft("Plans", "Direct"), Duration::from_secs(60))
        .await?;
    let restored = test.engine.cancel_send(ACCOUNT, entry.id).await?;
    assert_eq!(subjects(&test.engine).await?, ["Plans"]);
    assert!(body_of(&test.engine, restored.id).await?.contains("Direct"));
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.remote_drafts().len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_provider_without_drafts_keeps_them_on_this_device() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    pass(&test.engine, &provider).await?;
    test.engine
        .save_draft(ACCOUNT, None, &draft("Local", "x"))
        .await?;
    pass(&test.engine, &provider).await?;

    assert!(provider.remote_drafts().is_empty());
    assert!(!test.engine.drafts(ACCOUNT).await?[0].on_provider);
    assert_eq!(test.engine.unsent_work(ACCOUNT).await?.unsynced_drafts, 1);
    Ok(())
}

#[tokio::test]
async fn unsynced_drafts_are_counted_for_the_removal_warning() -> TestResult {
    let (test, provider) = setup().await?;
    test.engine
        .save_draft(ACCOUNT, None, &draft("Plans", "x"))
        .await?;
    assert_eq!(test.engine.unsent_work(ACCOUNT).await?.unsynced_drafts, 1);
    pass(&test.engine, &provider).await?;
    assert_eq!(test.engine.unsent_work(ACCOUNT).await?.unsynced_drafts, 0);
    Ok(())
}

#[tokio::test]
async fn the_worker_pushes_a_draft_when_it_has_been_left_alone_without_waiting_for_a_poll()
-> TestResult {
    let (test, provider) = setup().await?;
    let hour_between_polls = SyncSettings {
        poll_interval: Duration::from_secs(3600),
        draft_push_delay: Duration::from_millis(300),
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
        .save_draft(ACCOUNT, None, &draft("Plans", "x"))
        .await?;

    tokio::time::timeout(Duration::from_secs(10), async {
        while provider.remote_drafts().is_empty() {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await?;
    assert_eq!(provider.remote_drafts().len(), 1);
    test.engine.stop_sync(ACCOUNT).await;
    Ok(())
}

#[tokio::test]
async fn rich_drafts_survive_restart_provider_sync_and_send_undo() -> TestResult {
    let (test, provider) = setup().await?;
    let html = "<h2>Plans</h2><p>Meet at <strong>noon</strong>.</p>";
    let written = Draft {
        body_html_v1: Some(html.into()),
        ..draft("Plans", "Plans\nMeet at noon.")
    };
    let id = test.engine.save_draft(ACCOUNT, None, &written).await?;
    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    assert!(reopened.draft(ACCOUNT, id).await? == written);

    pass(&test.engine, &provider).await?;
    assert_rich_mime(&provider.remote_drafts()[0].1, &written.body, html);

    let queued = test
        .engine
        .send_draft(ACCOUNT, id, Duration::from_secs(60))
        .await?;
    let restored = test.engine.cancel_send(ACCOUNT, queued.id).await?;
    assert!(restored.draft == written);
    assert!(test.engine.draft(ACCOUNT, restored.id).await? == written);

    test.engine
        .send_draft(ACCOUNT, restored.id, Duration::ZERO)
        .await?;
    pass(&test.engine, &provider).await?;
    assert_rich_mime(&provider.send_attempts()[0], &written.body, html);
    Ok(())
}

fn assert_rich_mime(raw: &[u8], text: &str, html: &str) {
    let parsed = mail_parser::MessageParser::default()
        .parse(raw)
        .expect("provider receives parseable MIME");
    assert_eq!(
        parsed
            .body_text(0)
            .as_deref()
            .map(|body| body.trim_end().replace("\r\n", "\n")),
        Some(text.to_owned())
    );
    assert_eq!(
        parsed.body_html(0).as_deref().map(str::trim_end),
        Some(html)
    );
    assert!(String::from_utf8_lossy(raw).contains("multipart/alternative"));
}

#[tokio::test]
async fn externally_edited_rich_drafts_import_only_supported_html() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test
        .engine
        .save_draft(ACCOUNT, None, &draft("Plans", "Original"))
        .await?;
    pass(&test.engine, &provider).await?;
    let reference = &provider.remote_drafts()[0].0;
    let raw = b"From: me@example.test\r\nTo: ana@example.test\r\nSubject: Plans\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n<p style=\"color:red\"><strong>Edited</strong><img src=\"https://example.test/track\"></p>";
    provider.edit_remote_draft(reference, raw);
    pass(&test.engine, &provider).await?;

    let imported = test.engine.draft(ACCOUNT, id).await?;
    assert!(imported.body.contains("Edited"));
    assert_eq!(
        imported.body_html_v1.as_deref(),
        Some("<p><strong>Edited</strong></p>")
    );
    Ok(())
}
