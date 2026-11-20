//! Draft attachments: copied into the account's storage before the call returns,
//! protected from eviction, kept in step with the provider's draft, carried by the
//! sent message and given back by an undo.
mod common;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::{TestEngine, TestResult, message_with_attachment, profile};
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, AttachmentSource, Draft, DraftId, Engine, Error, MAX_DRAFT_ATTACHMENT_BYTES,
    SyncFailure, SyncSettings, mime,
};

const ACCOUNT: AccountId = AccountId(1);

fn settings() -> SyncSettings {
    SyncSettings {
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

fn draft() -> Draft {
    Draft {
        to: "Ana Silva <ana@example.test>".into(),
        subject: "Contract".into(),
        body: "Signed copy attached.".into(),
        ..Draft::default()
    }
}

fn bytes(seed: u8, length: usize) -> Vec<u8> {
    (0..length)
        .map(|n| u8::try_from((n * 17 + usize::from(seed) * 5) % 251).unwrap_or(0))
        .collect()
}

fn stored_files(test: &TestEngine) -> usize {
    fn count(directory: &std::path::Path) -> usize {
        std::fs::read_dir(directory)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| {
                if entry.path().is_dir() {
                    count(&entry.path())
                } else {
                    1
                }
            })
            .sum()
    }
    count(
        &test
            .accounts_directory
            .join("1")
            .join("attachments")
            .join("objects"),
    )
}

async fn draft_with_file(
    test: &TestEngine,
    content: &[u8],
) -> Result<DraftId, Box<dyn std::error::Error>> {
    let id = test.engine.save_draft(ACCOUNT, None, &draft()).await?;
    test.engine
        .add_draft_attachment(
            ACCOUNT,
            id,
            "contract.pdf",
            "application/pdf",
            AttachmentSource::Bytes(content.to_vec()),
        )
        .await?;
    Ok(id)
}

#[tokio::test]
async fn an_attached_file_is_copied_in_before_the_call_returns() -> TestResult {
    let (test, _provider) = setup().await?;
    let id = test.engine.save_draft(ACCOUNT, None, &draft()).await?;
    let original: PathBuf = test.accounts_directory.join("picked.pdf");
    std::fs::create_dir_all(&test.accounts_directory)?;
    let content = bytes(1, 200_000);
    std::fs::write(&original, &content)?;

    let attached = test
        .engine
        .add_draft_attachment(
            ACCOUNT,
            id,
            "../picked.pdf",
            "application/pdf",
            AttachmentSource::Path(original.clone()),
        )
        .await?;

    // The person's original can go; the draft has its own copy.
    std::fs::remove_file(&original)?;
    assert_eq!(attached.file_name, "_picked.pdf", "the name is cleaned");
    assert_eq!(attached.size, 200_000);
    assert_eq!(stored_files(&test), 1);
    let listed = test.engine.draft_attachments(ACCOUNT, id).await?;
    assert!(listed == [attached]);
    Ok(())
}

#[tokio::test]
async fn a_draft_attachment_survives_a_forced_restart_and_eviction() -> TestResult {
    let (test, provider) = setup().await?;
    let id = draft_with_file(&test, &bytes(2, 50_000)).await?;

    // A restart that never ran shutdown: the engine is simply dropped and reopened.
    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Test", provider.capabilities()))
        .await?;
    let report = reopened.evict_attachments(ACCOUNT, 0).await?;

    assert_eq!(report.files, 0, "a draft's file is never evicted");
    assert_eq!(reopened.draft_attachments(ACCOUNT, id).await?.len(), 1);
    assert_eq!(stored_files(&test), 1);
    Ok(())
}

#[tokio::test]
async fn the_provider_draft_carries_the_attachment() -> TestResult {
    let (test, provider) = setup().await?;
    let content = bytes(3, 30_000);
    draft_with_file(&test, &content).await?;

    pass(&test.engine, &provider).await?;

    let remote = provider.remote_drafts();
    assert_eq!(remote.len(), 1);
    let parsed = mime::parse(&remote[0].1);
    assert_eq!(parsed.attachments.len(), 1);
    assert_eq!(parsed.attachments[0].file_name, "contract.pdf");
    assert_eq!(parsed.attachments[0].content_type, "application/pdf");
    assert_eq!(
        mime::extract_attachment(&remote[0].1, parsed.attachments[0].part, 1 << 20),
        Some(content)
    );
    assert_eq!(parsed.body.trim_end(), "Signed copy attached.");
    Ok(())
}

#[tokio::test]
async fn attaching_or_removing_a_file_is_an_edit_that_reaches_the_provider() -> TestResult {
    let (test, provider) = setup().await?;
    let id = test.engine.save_draft(ACCOUNT, None, &draft()).await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.draft_saves(), 1);

    let attached = test
        .engine
        .add_draft_attachment(
            ACCOUNT,
            id,
            "a.txt",
            "text/plain",
            AttachmentSource::Bytes(b"hello".to_vec()),
        )
        .await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.draft_saves(), 2);
    assert_eq!(
        mime::parse(&provider.remote_drafts()[0].1)
            .attachments
            .len(),
        1
    );

    test.engine
        .remove_draft_attachment(ACCOUNT, id, attached.id)
        .await?;
    pass(&test.engine, &provider).await?;
    assert_eq!(provider.draft_saves(), 3);
    assert!(
        mime::parse(&provider.remote_drafts()[0].1)
            .attachments
            .is_empty()
    );
    assert_eq!(
        stored_files(&test),
        0,
        "nothing refers to the file any more"
    );
    Ok(())
}

#[tokio::test]
async fn a_sent_message_carries_the_files_and_the_provider_gets_them() -> TestResult {
    let (test, provider) = setup().await?;
    let content = bytes(4, 40_000);
    let id = draft_with_file(&test, &content).await?;

    test.engine.send_draft(ACCOUNT, id, Duration::ZERO).await?;
    pass(&test.engine, &provider).await?;

    let sent = provider.send_attempts();
    assert_eq!(sent.len(), 1);
    let parsed = mime::parse(&sent[0]);
    assert_eq!(parsed.attachments.len(), 1);
    assert_eq!(
        mime::extract_attachment(&sent[0], parsed.attachments[0].part, 1 << 20),
        Some(content)
    );
    // Sent: the files are free to be evicted.
    test.engine.evict_attachments(ACCOUNT, 0).await?;
    assert_eq!(stored_files(&test), 0);
    Ok(())
}

#[tokio::test]
async fn an_unsent_message_protects_its_files_and_an_undo_gives_them_back() -> TestResult {
    let (test, _provider) = setup().await?;
    let id = draft_with_file(&test, &bytes(5, 20_000)).await?;
    let waiting = test
        .engine
        .send_draft(ACCOUNT, id, Duration::from_secs(60))
        .await?;
    assert_eq!(
        test.engine.draft_attachments(ACCOUNT, id).await.err(),
        Some(Error::OperationUnavailable),
        "the draft left the drafts"
    );

    let report = test.engine.evict_attachments(ACCOUNT, 0).await?;
    assert_eq!(report.files, 0, "protected while the message is unsent");

    let restored = test.engine.cancel_send(ACCOUNT, waiting.id).await?;

    let files = test.engine.draft_attachments(ACCOUNT, restored.id).await?;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file_name, "contract.pdf");
    assert_eq!(stored_files(&test), 1);
    Ok(())
}

#[tokio::test]
async fn a_file_that_cannot_be_read_stops_the_send_instead_of_dropping_it() -> TestResult {
    let (test, provider) = setup().await?;
    let id = draft_with_file(&test, &bytes(6, 10_000)).await?;
    let objects = test
        .accounts_directory
        .join("1")
        .join("attachments")
        .join("objects");
    for entry in std::fs::read_dir(&objects)?.flatten() {
        std::fs::remove_dir_all(entry.path())?;
    }

    let outcome = test.engine.send_draft(ACCOUNT, id, Duration::ZERO).await;

    assert_eq!(outcome.err(), Some(Error::AttachmentStorageUnavailable));
    pass(&test.engine, &provider).await?;
    assert!(provider.send_attempts().is_empty());
    assert_eq!(
        test.engine.draft_attachments(ACCOUNT, id).await?.len(),
        1,
        "the draft is kept"
    );
    Ok(())
}

#[tokio::test]
async fn files_are_bounded_per_file_per_draft_and_in_number() -> TestResult {
    let (test, _provider) = setup().await?;
    let id = test.engine.save_draft(ACCOUNT, None, &draft()).await?;
    let too_big = vec![0_u8; usize::try_from(MAX_DRAFT_ATTACHMENT_BYTES)? + 1];
    let refused = test
        .engine
        .add_draft_attachment(
            ACCOUNT,
            id,
            "big.bin",
            "application/octet-stream",
            AttachmentSource::Bytes(too_big),
        )
        .await;
    assert_eq!(refused.err(), Some(Error::AttachmentTooLarge));

    let big = || AttachmentSource::Bytes(vec![1_u8; 13 * 1024 * 1024]);
    test.engine
        .add_draft_attachment(ACCOUNT, id, "one.bin", "application/octet-stream", big())
        .await?;
    let over_total = test
        .engine
        .add_draft_attachment(ACCOUNT, id, "two.bin", "application/octet-stream", big())
        .await;
    assert_eq!(over_total.err(), Some(Error::MessageTooLarge));
    assert_eq!(test.engine.draft_attachments(ACCOUNT, id).await?.len(), 1);

    let missing = test
        .engine
        .add_draft_attachment(
            ACCOUNT,
            DraftId(999),
            "x",
            "text/plain",
            AttachmentSource::Bytes(vec![1]),
        )
        .await;
    assert_eq!(missing.err(), Some(Error::OperationUnavailable));
    let unreadable = test
        .engine
        .add_draft_attachment(
            ACCOUNT,
            id,
            "x",
            "text/plain",
            AttachmentSource::Path(test.accounts_directory.join("does-not-exist")),
        )
        .await;
    assert_eq!(unreadable.err(), Some(Error::AttachmentStorageUnavailable));
    Ok(())
}

#[tokio::test]
async fn discarding_a_draft_frees_its_files() -> TestResult {
    let (test, _provider) = setup().await?;
    let id = draft_with_file(&test, &bytes(7, 10_000)).await?;
    assert_eq!(stored_files(&test), 1);

    test.engine.discard_draft_by_id(ACCOUNT, id).await?;
    test.engine.evict_attachments(ACCOUNT, u64::MAX).await?;

    assert_eq!(
        stored_files(&test),
        0,
        "nothing refers to it, so it goes at once"
    );
    Ok(())
}

#[tokio::test]
async fn a_draft_with_files_made_in_another_client_arrives_with_them() -> TestResult {
    let (test, provider) = setup().await?;
    let content = bytes(8, 15_000);
    provider.put_remote_draft(&message_with_attachment(
        "From elsewhere",
        "terms.pdf",
        &content,
    ));

    pass(&test.engine, &provider).await?;

    let drafts = test.engine.drafts(ACCOUNT).await?;
    assert_eq!(drafts.len(), 1);
    let files = test.engine.draft_attachments(ACCOUNT, drafts[0].id).await?;
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].file_name, "terms.pdf");
    assert_eq!(files[0].size, 15_000);
    // Importing is not an edit: nothing is pushed back.
    assert!(test.engine.drafts(ACCOUNT).await?[0].on_provider);
    assert_eq!(provider.draft_saves(), 0);
    Ok(())
}

#[tokio::test]
async fn an_edit_elsewhere_that_removes_the_file_removes_it_here_without_pushing_back() -> TestResult
{
    let (test, provider) = setup().await?;
    let id = draft_with_file(&test, &bytes(9, 12_000)).await?;
    pass(&test.engine, &provider).await?;
    let reference = provider.remote_drafts()[0].0.clone();
    let saves = provider.draft_saves();

    provider.edit_remote_draft(
        &reference,
        b"From: Me <me@example.test>\r\nTo: Ana <ana@example.test>\r\nSubject: Contract\r\n\
Message-ID: <edited@elsewhere.test>\r\n\r\nEdited elsewhere.\r\n",
    );
    pass(&test.engine, &provider).await?;

    assert_eq!(
        test.engine.draft(ACCOUNT, id).await?.body.trim_end(),
        "Edited elsewhere."
    );
    assert!(test.engine.draft_attachments(ACCOUNT, id).await?.is_empty());
    assert_eq!(
        provider.draft_saves(),
        saves,
        "the provider's version is not overwritten"
    );
    Ok(())
}

#[tokio::test]
async fn failed_remote_attachment_import_keeps_the_old_draft_and_retries() -> TestResult {
    let (test, provider) = setup().await?;
    let original = bytes(1, 200);
    let replacement = bytes(2, 200);
    let draft_id = draft_with_file(&test, &original).await?;
    pass(&test.engine, &provider).await?;
    let reference = provider.remote_drafts()[0].0.clone();

    let mut raw = b"To: ana@example.test\r\n".to_vec();
    raw.extend(message_with_attachment(
        "Edited elsewhere",
        "contract.pdf",
        &replacement,
    ));
    provider.edit_remote_draft(&reference, &raw);
    let objects = test.accounts_directory.join("1/attachments/objects");
    let backup = objects.with_extension("saved");
    std::fs::rename(&objects, &backup)?;
    std::fs::write(&objects, b"simulate an unavailable object directory")?;

    pass(&test.engine, &provider).await?;
    assert_eq!(
        test.engine.draft(ACCOUNT, draft_id).await?.subject,
        "Contract"
    );
    assert_eq!(
        test.engine
            .draft_attachments(ACCOUNT, draft_id)
            .await?
            .len(),
        1
    );
    assert_eq!(provider.draft_saves(), 1, "the remote edit stays intact");

    std::fs::remove_file(&objects)?;
    std::fs::rename(&backup, &objects)?;
    pass(&test.engine, &provider).await?;
    assert_eq!(
        test.engine.draft(ACCOUNT, draft_id).await?.subject,
        "Edited elsewhere"
    );

    test.engine
        .send_draft(ACCOUNT, draft_id, Duration::ZERO)
        .await?;
    pass(&test.engine, &provider).await?;
    let sent = provider.send_attempts();
    assert_eq!(sent.len(), 1);
    let parsed = mime::parse(&sent[0]);
    assert_eq!(
        mime::extract_attachment(&sent[0], parsed.attachments[0].part, 1024),
        Some(replacement),
        "equal names and sizes do not imply equal contents"
    );
    Ok(())
}

#[tokio::test]
async fn concurrent_attachments_get_distinct_receipts_and_respect_the_count_limit() -> TestResult {
    let (test, _provider) = setup().await?;
    let draft_id = test.engine.save_draft(ACCOUNT, None, &draft()).await?;
    let attach = |name| {
        test.engine.add_draft_attachment(
            ACCOUNT,
            draft_id,
            name,
            "application/octet-stream",
            AttachmentSource::Bytes(vec![42]),
        )
    };
    let (first, second) = tokio::join!(attach("first"), attach("second"));
    let (first, second) = (first?, second?);
    assert_ne!(first.id, second.id);
    assert_eq!(first.file_name, "first");
    assert_eq!(second.file_name, "second");

    for _ in 2..hotkey_engine::MAX_DRAFT_ATTACHMENT_COUNT - 1 {
        attach("filler").await?;
    }
    let (first, second) = tokio::join!(attach("one"), attach("two"));
    assert_eq!(usize::from(first.is_ok()) + usize::from(second.is_ok()), 1);
    assert_eq!(
        first.err().or_else(|| second.err()),
        Some(Error::MessageTooLarge)
    );
    assert_eq!(
        test.engine
            .draft_attachments(ACCOUNT, draft_id)
            .await?
            .len(),
        hotkey_engine::MAX_DRAFT_ATTACHMENT_COUNT
    );
    Ok(())
}

#[tokio::test]
async fn same_size_corruption_cannot_be_sent_as_a_draft_attachment() -> TestResult {
    let (test, provider) = setup().await?;
    let id = draft_with_file(&test, b"original file").await?;
    let objects = test.accounts_directory.join("1/attachments/objects");
    for shard in std::fs::read_dir(&objects)? {
        for file in std::fs::read_dir(shard?.path())? {
            std::fs::write(file?.path(), b"damaged bytes")?;
        }
    }
    assert_eq!(
        test.engine
            .send_draft(ACCOUNT, id, Duration::ZERO)
            .await
            .err(),
        Some(Error::AttachmentStorageUnavailable)
    );
    assert!(provider.send_attempts().is_empty());
    assert_eq!(test.engine.draft_attachments(ACCOUNT, id).await?.len(), 1);
    Ok(())
}
