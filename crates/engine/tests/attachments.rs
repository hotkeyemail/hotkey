//! Received attachments end to end: on-demand fetch on the foreground lane, offline
//! afterwards, keep-offline, eviction that spares kept files, and the startup sweep.
mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use common::fake_provider::{FakeProvider, Shape};
use common::lane_probe::LaneProbe;
use common::{TestEngine, TestResult, message_with_attachment, profile};
use hotkey_engine::budget::Lane;
use hotkey_engine::provider::MailProvider;
use hotkey_engine::{
    AccountId, Attachment, AttachmentId, Engine, Error, MessageId, PageRequest, SyncSettings,
};

const ACCOUNT: AccountId = AccountId(1);

fn settings() -> SyncSettings {
    SyncSettings {
        recent_messages: 10,
        page_size: 10,
        backfill_pages_per_pass: 2,
        poll_interval: Duration::from_secs(3600),
        ..SyncSettings::default()
    }
}

/// Bytes that do not compress and differ per `seed`.
fn content(seed: u8, length: usize) -> Vec<u8> {
    (0..length)
        .map(|n| u8::try_from((n * 31 + usize::from(seed) * 7) % 251).unwrap_or(0))
        .collect()
}

async fn synced(provider: &Arc<FakeProvider>) -> Result<TestEngine, Box<dyn std::error::Error>> {
    let test = TestEngine::new();
    test.engine
        .open_account(ACCOUNT, profile("Files", provider.capabilities()))
        .await?;
    test.engine
        .synchronize_once(ACCOUNT, provider, settings())
        .await?;
    Ok(test)
}

async fn attachment_of(
    engine: &Engine,
    subject: &str,
) -> Result<Attachment, Box<dyn std::error::Error>> {
    let page = engine.inbox(ACCOUNT, PageRequest::newest(100)?).await?;
    let message = page
        .messages
        .into_iter()
        .find(|message| message.subject == subject)
        .ok_or("message not found")?;
    engine
        .attachments(ACCOUNT, message.id)
        .await?
        .into_iter()
        .next()
        .ok_or_else(|| "no attachment".into())
}

fn objects(test: &TestEngine) -> Vec<PathBuf> {
    fn walk(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, found);
            } else {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    walk(
        &test
            .accounts_directory
            .join("1")
            .join("attachments")
            .join("objects"),
        &mut found,
    );
    found
}

fn export_directory(test: &TestEngine) -> PathBuf {
    test.accounts_directory.join("exported")
}

#[tokio::test]
async fn a_kept_raw_copy_serves_the_attachment_without_the_provider() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Plan", 10);
    let bytes = content(1, 50_000);
    provider.set_raw("m1", message_with_attachment("Plan", "plan.bin", &bytes));
    let test = synced(&provider).await?;
    let attachment = attachment_of(&test.engine, "Plan").await?;
    assert!(!attachment.downloaded);
    assert!(attachment.available_offline, "the raw copy holds it");
    assert_eq!(attachment.size, 50_000);

    // No worker is running, so there is no provider to ask: the raw copy answers.
    let first = test
        .engine
        .export_attachment(ACCOUNT, attachment.id, &export_directory(&test))
        .await?;
    let second = test
        .engine
        .export_attachment(ACCOUNT, attachment.id, &export_directory(&test))
        .await?;

    assert_eq!(std::fs::read(&first)?, bytes);
    assert_eq!(
        first.file_name().and_then(|name| name.to_str()),
        Some("plan.bin")
    );
    assert_eq!(
        second.file_name().and_then(|name| name.to_str()),
        Some("plan (1).bin"),
        "an exported copy never overwrites another"
    );
    assert!(attachment_of(&test.engine, "Plan").await?.downloaded);
    assert_eq!(objects(&test).len(), 1);
    Ok(())
}

/// A message too large to keep a raw copy of, so its attachment needs the provider.
fn large_message(subject: &str, bytes: &[u8]) -> Vec<u8> {
    message_with_attachment(subject, "big.bin", bytes)
}

#[tokio::test]
async fn an_on_demand_fetch_is_foreground_work_and_works_offline_afterwards() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Large", 10);
    let bytes = content(2, 2_000_000);
    provider.set_raw("m1", large_message("Large", &bytes));
    let test = synced(&provider).await?;
    let attachment = attachment_of(&test.engine, "Large").await?;
    assert!(!attachment.available_offline, "over the raw copy limit");
    // Signed out or not started: nothing can be fetched.
    assert_eq!(
        test.engine
            .download_attachment(ACCOUNT, attachment.id)
            .await
            .err(),
        Some(Error::ProviderUnavailable)
    );

    let probe = LaneProbe::new(Arc::clone(&provider) as Arc<dyn MailProvider>);
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&probe) as Arc<dyn MailProvider>,
            settings(),
            Arc::new(|_, _| {}),
        )
        .await?;
    test.engine
        .download_attachment(ACCOUNT, attachment.id)
        .await?;

    assert_eq!(probe.attachment_lanes(), [Some(Lane::Foreground)]);
    let stored = attachment_of(&test.engine, "Large").await?;
    assert!(stored.downloaded && stored.available_offline);

    // Offline afterwards: with the worker stopped the stored file still opens.
    test.engine.stop_sync(ACCOUNT).await;
    let path = test
        .engine
        .export_attachment(ACCOUNT, attachment.id, &export_directory(&test))
        .await?;
    assert_eq!(std::fs::read(path)?, bytes);
    assert_eq!(probe.attachment_lanes().len(), 1, "no second fetch");
    Ok(())
}

#[tokio::test]
async fn keeping_an_attachment_offline_pins_it_and_completes_the_raw_copy() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Large", 10);
    provider.set_raw("m1", large_message("Large", &content(3, 2_500_000)));
    let test = synced(&provider).await?;
    let attachment = attachment_of(&test.engine, "Large").await?;
    let message = attachment.message;
    assert_eq!(
        test.engine.raw_message(ACCOUNT, message).await.err(),
        Some(Error::RawCopyUnavailable)
    );
    let probe = LaneProbe::new(Arc::clone(&provider) as Arc<dyn MailProvider>);
    test.engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&probe) as Arc<dyn MailProvider>,
            settings(),
            Arc::new(|_, _| {}),
        )
        .await?;

    test.engine
        .keep_attachment_offline(ACCOUNT, attachment.id, true)
        .await?;

    let kept = attachment_of(&test.engine, "Large").await?;
    assert!(kept.keep_offline && kept.downloaded);
    assert!(
        test.engine.raw_message(ACCOUNT, message).await?.len() > 2_500_000,
        "keeping offline completed the raw copy"
    );
    assert!(
        probe
            .raw_lanes()
            .iter()
            .all(|lane| *lane == Some(Lane::Foreground))
    );

    // Letting go makes it evictable again.
    test.engine
        .keep_attachment_offline(ACCOUNT, attachment.id, false)
        .await?;
    assert!(!attachment_of(&test.engine, "Large").await?.keep_offline);
    Ok(())
}

#[tokio::test]
async fn eviction_removes_the_least_recently_used_and_never_a_kept_file() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    for (index, subject) in ["One", "Two", "Three"].into_iter().enumerate() {
        let reference = format!("m{index}");
        provider.deliver(&reference, subject, 10 + i64::try_from(index)?);
        provider.set_raw(
            &reference,
            message_with_attachment(
                subject,
                &format!("{subject}.bin"),
                &content(u8::try_from(index)? + 10, 40_000),
            ),
        );
    }
    let test = synced(&provider).await?;
    for subject in ["One", "Two", "Three"] {
        let attachment = attachment_of(&test.engine, subject).await?;
        test.engine
            .download_attachment(ACCOUNT, attachment.id)
            .await?;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let one = attachment_of(&test.engine, "One").await?;
    test.engine
        .keep_attachment_offline(ACCOUNT, one.id, true)
        .await?;
    assert_eq!(objects(&test).len(), 3);

    // Room for one evictable file: the kept file does not count against the budget.
    let report = test.engine.evict_attachments(ACCOUNT, 45_000).await?;

    assert_eq!(report.files, 1, "the least recently used, \"Two\", goes");
    assert_eq!(report.bytes, 40_000);
    assert!(attachment_of(&test.engine, "One").await?.downloaded, "kept");
    assert!(!attachment_of(&test.engine, "Two").await?.downloaded);
    assert!(attachment_of(&test.engine, "Three").await?.downloaded);
    assert_eq!(objects(&test).len(), 2);

    let everything = test.engine.evict_attachments(ACCOUNT, 0).await?;
    assert_eq!(everything.files, 1);
    assert!(attachment_of(&test.engine, "One").await?.downloaded);
    assert!(attachment_of(&test.engine, "One").await?.keep_offline);
    assert_eq!(objects(&test).len(), 1);
    Ok(())
}

#[tokio::test]
async fn exporting_repairs_a_download_with_same_size_corruption() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let bytes = content(1, 50_000);
    provider.deliver("m1", "Plan", 10);
    provider.set_raw("m1", message_with_attachment("Plan", "plan.bin", &bytes));
    let test = synced(&provider).await?;
    let attachment = attachment_of(&test.engine, "Plan").await?;
    test.engine
        .download_attachment(ACCOUNT, attachment.id)
        .await?;
    let path = objects(&test).pop().ok_or("no stored file")?;
    std::fs::write(&path, vec![0; bytes.len()])?;

    let exported = test
        .engine
        .export_attachment(ACCOUNT, attachment.id, &export_directory(&test))
        .await?;

    assert_eq!(std::fs::read(&exported)?, bytes);
    assert_eq!(std::fs::read(&path)?, bytes);
    Ok(())
}

#[tokio::test]
async fn a_download_trims_the_cache_to_the_configured_limit() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    for (index, subject) in ["First", "Second"].into_iter().enumerate() {
        let reference = format!("m{index}");
        provider.deliver(&reference, subject, 10 + i64::try_from(index)?);
        provider.set_raw(
            &reference,
            message_with_attachment(
                subject,
                "a.bin",
                &content(u8::try_from(index)? + 20, 40_000),
            ),
        );
    }
    let test = synced(&provider).await?;
    test.engine.set_attachment_cache_limit(50_000);

    for subject in ["First", "Second"] {
        let attachment = attachment_of(&test.engine, subject).await?;
        test.engine
            .download_attachment(ACCOUNT, attachment.id)
            .await?;
        tokio::time::sleep(Duration::from_millis(5)).await;
    }

    assert!(!attachment_of(&test.engine, "First").await?.downloaded);
    assert!(attachment_of(&test.engine, "Second").await?.downloaded);
    Ok(())
}

#[tokio::test]
async fn reopening_removes_orphans_and_leftovers_and_forgets_missing_files() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    provider.deliver("m1", "Kept", 10);
    provider.set_raw(
        "m1",
        message_with_attachment("Kept", "k.bin", &content(4, 30_000)),
    );
    provider.deliver("m2", "Lost", 11);
    provider.set_raw(
        "m2",
        message_with_attachment("Lost", "l.bin", &content(5, 30_000)),
    );
    let test = synced(&provider).await?;
    for subject in ["Kept", "Lost"] {
        let attachment = attachment_of(&test.engine, subject).await?;
        test.engine
            .download_attachment(ACCOUNT, attachment.id)
            .await?;
    }
    test.engine.shutdown(Duration::from_secs(1)).await;
    let attachments = test.accounts_directory.join("1").join("attachments");
    // A file that was renamed into place but whose row was never committed.
    let orphan = attachments.join("objects").join("ab");
    std::fs::create_dir_all(&orphan)?;
    std::fs::write(orphan.join("ab".repeat(32)), b"orphan")?;
    // A write interrupted before the rename.
    std::fs::write(attachments.join("tmp").join("1-9.part"), b"half")?;
    // A downloaded file that went missing from disk.
    let lost = objects(&test)
        .into_iter()
        .find(|path| std::fs::metadata(path).is_ok_and(|meta| meta.len() == 30_000))
        .ok_or("no stored file")?;
    let lost_name = lost.file_name().map(std::ffi::OsStr::to_owned);
    assert!(lost_name.is_some());

    let reopened = Engine::new(test.accounts_directory.clone());
    reopened
        .open_account(ACCOUNT, profile("Files", provider.capabilities()))
        .await?;

    assert!(!orphan.join("ab".repeat(32)).exists(), "orphan swept");
    assert_eq!(std::fs::read_dir(attachments.join("tmp"))?.count(), 0);
    assert_eq!(objects(&test).len(), 2, "known files stay");
    // Deleting a stored file makes the next open forget it, and the bytes come
    // again from the raw copy when wanted.
    reopened.shutdown(Duration::from_secs(1)).await;
    std::fs::remove_file(&lost)?;
    let again = Engine::new(test.accounts_directory.clone());
    again
        .open_account(ACCOUNT, profile("Files", provider.capabilities()))
        .await?;
    let forgotten = (
        attachment_of(&again, "Kept").await?,
        attachment_of(&again, "Lost").await?,
    );
    assert_eq!(
        [forgotten.0.downloaded, forgotten.1.downloaded]
            .iter()
            .filter(|downloaded| !**downloaded)
            .count(),
        1,
        "exactly the missing one is forgotten"
    );
    let missing = if forgotten.0.downloaded {
        forgotten.1
    } else {
        forgotten.0
    };
    again.download_attachment(ACCOUNT, missing.id).await?;
    assert_eq!(objects(&test).len(), 2);
    Ok(())
}

#[tokio::test]
async fn an_unknown_attachment_is_not_found() -> TestResult {
    let provider = Arc::new(FakeProvider::new(Shape::Labels));
    let test = synced(&provider).await?;
    for result in [
        test.engine
            .download_attachment(ACCOUNT, AttachmentId(99))
            .await,
        test.engine
            .keep_attachment_offline(ACCOUNT, AttachmentId(99), true)
            .await,
    ] {
        assert_eq!(result.err(), Some(Error::AttachmentNotFound));
    }
    assert_eq!(
        test.engine.attachments(ACCOUNT, MessageId(5)).await.err(),
        Some(Error::MessageNotFound)
    );
    Ok(())
}
