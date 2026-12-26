//! The storage gate (docs/storage-design.md, "Experiment and decision gate"), run
//! against the real schema with synthetic mail.
//!
//! Ordinary tests here check what must always hold: acknowledged work survives a
//! killed process, an interrupted sync resumes without losing or duplicating
//! mail, and accounts stay independent under concurrent load. The disk-full case
//! is in `src/store/tests.rs`, which can reach a store's connection.
//!
//! `measure_mixed_load` is the opt-in measurement run. It records latency
//! distributions, import rate, write-ahead log growth and cold start while a
//! full history imports, and prints them; nothing in it asserts a speed.
//!
//! ```sh
//! HOTKEY_GATE_MESSAGES=100000 cargo test --release -p hotkey-engine \
//!     --test storage_gate measure_mixed_load -- --ignored --nocapture
//! ```
mod common;

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use common::bulk_provider::BulkProvider;
use common::{
    FULL_ACCESS, TestResult, inbox_messages, label_mailboxes, profile, synthetic_message,
};
use hotkey_engine::provider::{
    Changes, ListedPage, MailProvider, ProviderError, ProviderFuture, RemoteMailbox, RemoteState,
};
use hotkey_engine::{
    AccountId, Change, Command as MailCommand, ConversationScope, ConversationSearchResults,
    Engine, MailboxId, MessageId, MessageTarget, NewMailbox, NewMessage, Outcome, PagePosition,
    PageRequest, RemoteLocation, ReplyHeaders, Role, SearchScope, SyncCoverage, SyncEvent,
    SyncSettings, ThreadId,
};
use sqlx::{Connection, SqliteConnection, sqlite::SqliteConnectOptions};

const ACCOUNT: AccountId = AccountId(1);
const INBOX: ConversationScope<'static> = ConversationScope::Mailbox {
    account: ACCOUNT,
    mailbox: None,
};

fn unique_directory(label: &str) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    let path = std::env::temp_dir().join(format!(
        "hotkey-gate-{label}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&path);
    path
}

struct RemoveOnDrop(PathBuf);

impl Drop for RemoveOnDrop {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn gate_settings() -> SyncSettings {
    SyncSettings {
        recent_messages: 200,
        page_size: 100,
        backfill_pages_per_pass: 1,
        poll_interval: Duration::from_secs(3600),
        ..SyncSettings::default()
    }
}

fn mail_database(accounts_directory: &Path, account: AccountId) -> PathBuf {
    accounts_directory
        .join(account.0.to_string())
        .join("mail.sqlite")
}

/// SQLite's own consistency check, plus the full-text index's.
async fn assert_database_is_sound(path: &Path) -> TestResult {
    let options = SqliteConnectOptions::new().filename(path);
    let mut connection = SqliteConnection::connect_with(&options).await?;
    let verdict: String = sqlx::query_scalar("PRAGMA integrity_check")
        .fetch_one(&mut connection)
        .await?;
    assert_eq!(verdict, "ok", "SQLite integrity check");
    // Raises an error if the index disagrees with the messages it covers.
    sqlx::query("INSERT INTO mail_search (mail_search, rank) VALUES ('integrity-check', 1)")
        .execute(&mut connection)
        .await?;
    Ok(())
}

// ------------------------------------------------------------ killed processes

/// Starts this test binary again, running only the named ignored test as a child
/// that works on `directory` and reports progress on stdout.
fn spawn_child(test: &str, directory: &Path) -> std::io::Result<Child> {
    Command::new(std::env::current_exe()?)
        .args([
            "--ignored",
            "--exact",
            test,
            "--nocapture",
            "--test-threads=1",
        ])
        .env("HOTKEY_GATE_DIR", directory)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
}

/// Reads the child's output until `wanted` lines starting with `prefix` have been
/// seen, then kills it with SIGKILL: no shutdown code runs. Returns the numbers
/// after the prefix, in order.
fn kill_after(child: &mut Child, prefix: &str, wanted: usize) -> Result<Vec<u64>, String> {
    let stdout = child.stdout.take().ok_or("the child has no stdout")?;
    let mut seen = Vec::new();
    for line in BufReader::new(stdout).lines() {
        let line = line.map_err(|error| error.to_string())?;
        if let Some(number) = line.strip_prefix(prefix) {
            seen.push(
                number
                    .trim()
                    .parse()
                    .map_err(|_| format!("bad line {line:?}"))?,
            );
            if seen.len() == wanted {
                break;
            }
        }
    }
    child.kill().map_err(|error| error.to_string())?;
    child.wait().map_err(|error| error.to_string())?;
    if seen.len() < wanted {
        return Err(format!(
            "the child stopped after {} of {wanted} reports",
            seen.len()
        ));
    }
    Ok(seen)
}

/// Child: organize one message after another, reporting each acknowledged one.
#[tokio::test]
#[ignore = "runs as the child of acknowledged_changes_survive_a_killed_process"]
async fn gate_child_organize() -> TestResult {
    let Ok(directory) = std::env::var("HOTKEY_GATE_DIR") else {
        return Ok(());
    };
    let engine = Engine::new(PathBuf::from(directory));
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let mailboxes = engine.add_mailboxes(ACCOUNT, &label_mailboxes()).await?;
    let messages: Vec<_> = (1..=2000)
        .map(|index| synthetic_message(index, "Gate", &[mailboxes[0]]))
        .collect();
    engine.add_messages(ACCOUNT, &messages).await?;
    println!("READY");
    for number in 1..=2000_u32 {
        let target = MessageTarget {
            account_id: ACCOUNT,
            message_id: MessageId(number),
        };
        let command = MailCommand {
            target,
            change: Change::SetUnread(false),
        };
        // Acknowledged means durable: only now is it reported.
        let outcome = engine.execute(command).await?;
        assert!(matches!(outcome, Outcome::Recorded { .. }));
        println!("ACK {number}");
    }
    Ok(())
}

#[tokio::test]
async fn acknowledged_changes_survive_a_killed_process() -> TestResult {
    let directory = unique_directory("organize");
    let _cleanup = RemoveOnDrop(directory.clone());
    let mut child = spawn_child("gate_child_organize", &directory)?;
    let acknowledged = kill_after(&mut child, "ACK ", 60)?;

    let engine = Engine::new(directory.clone());
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    for number in acknowledged.iter().copied() {
        let id = u32::try_from(number)?;
        let message = engine.message(ACCOUNT, MessageId(id)).await?;
        assert!(
            !message.state.unread,
            "acknowledged change {number} was lost"
        );
    }
    // At least the acknowledged operations are queued for the provider. One more
    // may exist if the kill landed between its commit and its report.
    let queued = engine.unsent_work(ACCOUNT).await?.pending_operations;
    assert!(
        u64::from(queued) >= acknowledged.len() as u64,
        "{queued} queued but {} were acknowledged",
        acknowledged.len()
    );
    engine.shutdown(Duration::from_secs(1)).await;
    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await
}

/// Child: synchronize a large mailbox pass after pass, reporting each pass.
#[tokio::test]
#[ignore = "runs as the child of an_interrupted_sync_resumes_without_losing_or_duplicating_mail"]
async fn gate_child_sync() -> TestResult {
    let Ok(directory) = std::env::var("HOTKEY_GATE_DIR") else {
        return Ok(());
    };
    let engine = Engine::new(PathBuf::from(directory));
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let provider = Arc::new(BulkProvider::new(SYNC_MESSAGES));
    println!("READY");
    for pass in 1_u64.. {
        engine
            .synchronize_once(ACCOUNT, &provider, gate_settings())
            .await?;
        println!("PASS {pass}");
    }
    Ok(())
}

const SYNC_MESSAGES: u64 = 3000;

#[tokio::test]
async fn an_interrupted_sync_resumes_without_losing_or_duplicating_mail() -> TestResult {
    let directory = unique_directory("sync");
    let _cleanup = RemoveOnDrop(directory.clone());
    let mut child = spawn_child("gate_child_sync", &directory)?;
    kill_after(&mut child, "PASS ", 4)?;

    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await?;
    let engine = Engine::new(directory.clone());
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let provider = Arc::new(BulkProvider::new(SYNC_MESSAGES));
    for _ in 0..100 {
        engine
            .synchronize_once(ACCOUNT, &provider, gate_settings())
            .await?;
        if engine.sync_coverage(ACCOUNT).await? == SyncCoverage::Complete {
            break;
        }
    }

    assert_eq!(engine.sync_coverage(ACCOUNT).await?, SyncCoverage::Complete);
    assert_eq!(
        inbox_messages(&engine, ACCOUNT).await?.len() as u64,
        SYNC_MESSAGES,
        "no mail lost or duplicated"
    );
    engine.shutdown(Duration::from_secs(1)).await;
    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await
}

// ---------------------------------------------------------------- attachments

/// The content of the `number`th attachment the child writes: different per number,
/// and large enough that a write takes more than one chunk.
fn gate_attachment(number: u32) -> Vec<u8> {
    (0..150_000_u32)
        .map(|n| {
            u8::try_from((n.wrapping_mul(31) ^ number.wrapping_mul(2_654_435_761)) >> 3 & 0xff)
                .unwrap_or(0)
        })
        .collect()
}

/// Child: attach one file after another to a draft, reporting each acknowledged one.
#[tokio::test]
#[ignore = "runs as the child of acknowledged_attachments_survive_a_killed_process"]
async fn gate_child_attach() -> TestResult {
    let Ok(directory) = std::env::var("HOTKEY_GATE_DIR") else {
        return Ok(());
    };
    let engine = Engine::new(PathBuf::from(directory));
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let mut draft = engine.save_draft(ACCOUNT, None, &gate_draft()).await?;
    println!("READY");
    for number in 1..=400_u32 {
        // A draft holds a bounded number of files, so a new one takes over.
        if number > 1 && (number - 1) % 10 == 0 {
            draft = engine.save_draft(ACCOUNT, None, &gate_draft()).await?;
        }
        engine
            .add_draft_attachment(
                ACCOUNT,
                draft,
                &format!("file-{number}.bin"),
                "application/octet-stream",
                hotkey_engine::AttachmentSource::Bytes(gate_attachment(number)),
            )
            .await?;
        // Acknowledged means the file is durable and recorded: only now is it reported.
        println!("ATTACHED {number}");
    }
    Ok(())
}

fn gate_draft() -> hotkey_engine::Draft {
    hotkey_engine::Draft {
        to: "ana@example.test".into(),
        ..hotkey_engine::Draft::default()
    }
}

fn stored_attachment_files(directory: &Path) -> Vec<PathBuf> {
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
        &directory
            .join(ACCOUNT.0.to_string())
            .join("attachments")
            .join("objects"),
        &mut found,
    );
    found
}

/// Every visible file hashes to its own name: a half-written file is never visible.
fn assert_files_are_whole(files: &[PathBuf]) -> TestResult {
    use sha2::{Digest, Sha256};
    for path in files {
        let content = std::fs::read(path)?;
        let digest = Sha256::digest(&content);
        let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some(hex.as_str()),
            "{} is not whole",
            path.display()
        );
    }
    Ok(())
}

#[tokio::test]
async fn acknowledged_attachments_survive_a_killed_process() -> TestResult {
    let directory = unique_directory("attach");
    let _cleanup = RemoveOnDrop(directory.clone());
    let mut child = spawn_child("gate_child_attach", &directory)?;
    let acknowledged = kill_after(&mut child, "ATTACHED ", 30)?;

    let engine = Engine::new(directory.clone());
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let drafts = engine.drafts(ACCOUNT).await?;
    let mut attached = Vec::new();
    for draft in &drafts {
        attached.extend(engine.draft_attachments(ACCOUNT, draft.id).await?);
    }
    // Every acknowledged attachment is listed, with the name and size it was given.
    // One more may exist if the kill landed between its commit and its report.
    assert!(attached.len() >= acknowledged.len());
    for number in &acknowledged {
        let wanted = format!("file-{number}.bin");
        let found = attached
            .iter()
            .find(|attachment| attachment.file_name == wanted)
            .ok_or_else(|| format!("acknowledged attachment {number} was lost"))?;
        assert_eq!(found.size, 150_000);
    }
    // Opening swept what the kill left behind: nothing in tmp, no file without a row,
    // and every file whole. Equal contents share a file, so compare distinct ones.
    let files = stored_attachment_files(&directory);
    assert_files_are_whole(&files)?;
    assert_eq!(files.len(), attached.len(), "no orphan and no missing file");
    let leftovers = std::fs::read_dir(
        directory
            .join(ACCOUNT.0.to_string())
            .join("attachments")
            .join("tmp"),
    )?
    .count();
    assert_eq!(leftovers, 0);
    // The files can be sent: queuing a message reads every one of a draft's back.
    for draft in &drafts {
        let outcome = engine
            .send_draft(ACCOUNT, draft.id, Duration::from_secs(60))
            .await;
        assert!(outcome.is_ok(), "the draft's files all read back");
    }
    engine.shutdown(Duration::from_secs(1)).await;
    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await
}

#[cfg(unix)]
#[tokio::test]
async fn a_disk_that_refuses_the_write_stores_no_attachment_and_acknowledges_none() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let directory = unique_directory("attach-full");
    let _cleanup = RemoveOnDrop(directory.clone());
    let engine = Engine::new(directory.clone());
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let draft = engine.save_draft(ACCOUNT, None, &gate_draft()).await?;
    let add = |name: &'static str| {
        engine.add_draft_attachment(
            ACCOUNT,
            draft,
            name,
            "application/octet-stream",
            hotkey_engine::AttachmentSource::Bytes(gate_attachment(7)),
        )
    };
    let tmp = directory
        .join(ACCOUNT.0.to_string())
        .join("attachments")
        .join("tmp");
    // A directory nothing can be created in stands in for a disk with no room.
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o555))?;
    if std::fs::File::create(tmp.join("probe")).is_ok() {
        // Permissions do not bind this user (root): the simulation cannot run.
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
        return Ok(());
    }

    let refused = add("first.bin").await;

    assert_eq!(
        refused.err(),
        Some(hotkey_engine::Error::AttachmentStorageUnavailable)
    );
    assert!(engine.draft_attachments(ACCOUNT, draft).await?.is_empty());
    assert!(stored_attachment_files(&directory).is_empty());

    // Room comes back: the same attachment is accepted and the draft is intact.
    std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755))?;
    add("first.bin").await?;
    assert_eq!(engine.draft_attachments(ACCOUNT, draft).await?.len(), 1);
    assert_files_are_whole(&stored_attachment_files(&directory))?;
    engine.shutdown(Duration::from_secs(1)).await;
    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await
}

// ------------------------------------------------------------- several accounts

/// A provider that always fails permanently.
struct RejectingProvider;

impl MailProvider for RejectingProvider {
    fn capabilities(&self) -> hotkey_engine::Capabilities {
        FULL_ACCESS
    }
    fn mailboxes(&self) -> ProviderFuture<'_, Vec<RemoteMailbox>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn scopes(&self) -> ProviderFuture<'_, Vec<String>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn current_cursor<'a>(&'a self, _: &'a str) -> ProviderFuture<'a, String> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn changes_since<'a>(&'a self, _: &'a str, _: &'a str) -> ProviderFuture<'a, Changes> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn list<'a>(
        &'a self,
        _: &'a str,
        _: Option<&'a str>,
        _: u32,
    ) -> ProviderFuture<'a, ListedPage> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn states<'a>(&'a self, _: &'a str, _: &'a [String]) -> ProviderFuture<'a, Vec<RemoteState>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
    fn raw<'a>(&'a self, _: &'a str, _: &'a str) -> ProviderFuture<'a, Vec<u8>> {
        Box::pin(async { Err(ProviderError::Failed) })
    }
}

async fn wait_until_complete(engine: &Engine, account: AccountId) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(120);
    while engine.sync_coverage(account).await? != SyncCoverage::Complete {
        if Instant::now() > deadline {
            return Err(format!("account {} did not finish syncing", account.0).into());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}

async fn total(engine: &Engine, account: AccountId) -> Result<usize, hotkey_engine::Error> {
    Ok(inbox_messages(engine, account).await?.len())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn accounts_syncing_together_stay_independent_even_when_one_fails() -> TestResult {
    let directory = unique_directory("accounts");
    let _cleanup = RemoveOnDrop(directory.clone());
    let engine = Engine::new(directory.clone());
    let (a, b, failing) = (AccountId(1), AccountId(2), AccountId(3));
    for account in [a, b, failing] {
        engine
            .open_account(account, profile("Gate", FULL_ACCESS))
            .await?;
    }
    let provider_a = Arc::new(BulkProvider::new(600));
    let provider_b = Arc::new(BulkProvider::new(400));
    let (events, mut received) = tokio::sync::mpsc::unbounded_channel();
    let observer = Arc::new(move |account: AccountId, event: SyncEvent| {
        let _ = events.send((account, event));
    });
    let settings = SyncSettings {
        backfill_pages_per_pass: 4,
        ..gate_settings()
    };
    engine
        .start_sync(a, provider_a, settings, observer.clone())
        .await?;
    engine
        .start_sync(
            b,
            Arc::clone(&provider_b) as Arc<dyn MailProvider>,
            settings,
            observer.clone(),
        )
        .await?;
    engine
        .start_sync(failing, Arc::new(RejectingProvider), settings, observer)
        .await?;

    wait_until_complete(&engine, a).await?;
    wait_until_complete(&engine, b).await?;

    assert_eq!(total(&engine, a).await?, 600);
    assert_eq!(total(&engine, b).await?, 400);
    assert_eq!(
        total(&engine, failing).await?,
        0,
        "the failing account stored nothing"
    );
    let failed = std::iter::from_fn(|| received.try_recv().ok())
        .any(|event| event == (failing, SyncEvent::Failed));
    assert!(failed, "the failure was reported for its own account");
    // Content never crosses accounts: message 600 exists only in the larger one.
    let found = async |account| {
        engine
            .search_conversations(SearchScope::Account(account), "600", 5, false, None)
            .await
            .map(|results| results.conversations.len())
    };
    assert_eq!(found(a).await?, 1);
    assert_eq!(found(b).await?, 0);

    // Removing one account mid-flight leaves the others syncing normally.
    engine.remove_account(a).await?;
    provider_b.deliver(10);
    engine.sync_now(b).await;
    let deadline = Instant::now() + Duration::from_secs(60);
    while total(&engine, b).await? != 410 {
        assert!(
            Instant::now() < deadline,
            "account b never received the new mail"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(
        !directory.join("1").exists(),
        "the removed account's mail is gone"
    );
    assert_eq!(total(&engine, failing).await?, 0);
    engine.shutdown(Duration::from_secs(5)).await;
    Ok(())
}

// ---------------------------------------------------------------- measurements

/// Sorted latencies in microseconds.
#[derive(Default)]
struct Samples(Vec<u64>);

impl Samples {
    fn record(&mut self, started: Instant) {
        self.0
            .push(u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX));
    }

    fn percentile(&self, percent: usize) -> u64 {
        let mut sorted = self.0.clone();
        sorted.sort_unstable();
        match sorted.len() {
            0 => 0,
            length => sorted[(length * percent / 100).min(length - 1)],
        }
    }

    fn summary(&self, name: &str) -> String {
        format!(
            "{name:<22} n={:<6} p50={:>7}us p95={:>7}us p99={:>7}us max={:>8}us",
            self.0.len(),
            self.percentile(50),
            self.percentile(95),
            self.percentile(99),
            self.0.iter().copied().max().unwrap_or(0)
        )
    }
}

fn file_size(path: &Path) -> u64 {
    std::fs::metadata(path).map_or(0, |metadata| metadata.len())
}

fn shell_output(program: &str, args: &[&str]) -> Option<String> {
    let output = match Command::new(program).args(args).output() {
        Ok(output) => output,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return None,
        Err(error) => {
            eprintln!("storage_gate: failed to run {program}: {error}");
            return None;
        }
    };
    if !output.status.success() {
        eprintln!("storage_gate: {program} exited with {}", output.status);
        return None;
    }
    let text = match String::from_utf8(output.stdout) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("storage_gate: {program} produced non-UTF-8 stdout: {error}");
            return None;
        }
    };
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(target_os = "linux")]
fn read_optional_file(path: &str) -> Option<String> {
    match std::fs::read_to_string(path) {
        Ok(content) => Some(content),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => {
            eprintln!("storage_gate: failed to read {path}: {error}");
            None
        }
    }
}

fn parse_linux_cpu_model(cpuinfo: &str) -> Option<String> {
    for key in ["model name", "Model", "Hardware"] {
        for line in cpuinfo.lines() {
            let Some((field, value)) = line.split_once(':') else {
                continue;
            };
            if field.trim() == key {
                let model = value.trim();
                if !model.is_empty() {
                    return Some(model.to_owned());
                }
            }
        }
    }
    None
}

fn parse_lscpu_model(lscpu: &str) -> Option<String> {
    for line in lscpu.lines() {
        let Some((field, value)) = line.split_once(':') else {
            continue;
        };
        if field.trim() == "Model name" {
            let model = value.trim();
            if !model.is_empty() {
                return Some(model.to_owned());
            }
        }
    }
    None
}

fn unquote_os_release_value(value: &str) -> &str {
    let trimmed = value.trim();
    trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .or_else(|| {
            trimmed
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''))
        })
        .unwrap_or(trimmed)
}

fn parse_os_release_pretty_name(os_release: &str) -> Option<String> {
    let mut name = None;
    let mut version = None;
    for line in os_release.lines() {
        let Some((key, raw_value)) = line.split_once('=') else {
            continue;
        };
        let value = unquote_os_release_value(raw_value);
        if value.is_empty() {
            continue;
        }
        match key.trim() {
            "PRETTY_NAME" => return Some(value.to_owned()),
            "NAME" => name = Some(value.to_owned()),
            "VERSION_ID" => version = Some(value.to_owned()),
            _ => {}
        }
    }
    match (name, version) {
        (Some(name), Some(version)) => Some(format!("{name} {version}")),
        (Some(name), None) => Some(name),
        _ => None,
    }
}

fn hardware_summary() -> String {
    let build = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    #[cfg(target_os = "macos")]
    let (cpu, os) = {
        let cpu = shell_output("sysctl", &["-n", "machdep.cpu.brand_string"])
            .unwrap_or_else(|| std::env::consts::ARCH.to_owned());
        let os = match (
            shell_output("sw_vers", &["-productName"]),
            shell_output("sw_vers", &["-productVersion"]),
        ) {
            (Some(name), Some(version)) => format!("{name} {version}"),
            (Some(name), None) => name,
            _ => std::env::consts::OS.to_owned(),
        };
        (cpu, os)
    };
    #[cfg(target_os = "linux")]
    let (cpu, os) = {
        let cpu = read_optional_file("/proc/cpuinfo")
            .and_then(|content| parse_linux_cpu_model(&content))
            .or_else(|| shell_output("lscpu", &[]).and_then(|content| parse_lscpu_model(&content)))
            .unwrap_or_else(|| std::env::consts::ARCH.to_owned());
        let distro = read_optional_file("/etc/os-release")
            .and_then(|content| parse_os_release_pretty_name(&content));
        let kernel = shell_output("uname", &["-sr"]);
        let arch = std::env::consts::ARCH;
        let os = match (distro, kernel) {
            (Some(distro), Some(kernel)) => format!("{distro} ({kernel} {arch})"),
            (Some(distro), None) => format!("{distro} ({arch})"),
            (None, Some(kernel)) => format!("{kernel} {arch}"),
            (None, None) => format!("{} {arch}", std::env::consts::OS),
        };
        (cpu, os)
    };
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    let (cpu, os) = (
        std::env::consts::ARCH.to_owned(),
        std::env::consts::OS.to_owned(),
    );
    format!("{cpu} | {os} | {build} build")
}

/// This process's resident memory in kilobytes.
fn resident_kilobytes() -> Option<u64> {
    let text = shell_output("ps", &["-o", "rss=", "-p", &std::process::id().to_string()])?;
    match text.parse() {
        Ok(kb) => Some(kb),
        Err(error) => {
            eprintln!("storage_gate: failed to parse ps rss {text:?}: {error}");
            None
        }
    }
}

const SPARSE_LABEL_NAME: &str = "GateSparse";
const SPARSE_LABEL_REF: &str = "GATE_SPARSE";
const SPARSE_LABEL_MESSAGES: usize = 8;
const LARGE_THREAD_REF: &str = "gate-large-thread";
const LARGE_THREAD_MESSAGES: u32 = 120;
const STRESS_EXTRA_MESSAGES: u32 = SPARSE_LABEL_MESSAGES as u32 + LARGE_THREAD_MESSAGES;

struct StressFixtures {
    sparse_label: MailboxId,
    large_thread: ThreadId,
}

/// Seeds a sparse custom label (8 messages spread across arrival history) and a
/// large Inbox thread (120 messages at the newest end of the Inbox). Uses stable
/// remote locations so repeated runs on a retained database remain idempotent.
async fn seed_stress_shapes(
    engine: &Engine,
    base_messages: u64,
) -> Result<StressFixtures, Box<dyn std::error::Error>> {
    let inbox = engine
        .mailboxes(ACCOUNT)
        .await?
        .into_iter()
        .find(|mailbox| mailbox.role == Some(Role::Inbox))
        .ok_or("account has no Inbox mailbox")?
        .id;
    let sparse_label = engine
        .add_mailboxes(
            ACCOUNT,
            &[NewMailbox {
                name: SPARSE_LABEL_NAME.into(),
                role: None,
                provider_ref: Some(SPARSE_LABEL_REF.into()),
                ..NewMailbox::default()
            }],
        )
        .await?[0];

    let mut extra = Vec::with_capacity(SPARSE_LABEL_MESSAGES + LARGE_THREAD_MESSAGES as usize);
    let step = (base_messages / (SPARSE_LABEL_MESSAGES as u64 + 1)).max(1);
    for index in 0..SPARSE_LABEL_MESSAGES {
        let ordinal = u64::try_from(index + 1)?;
        let received_at = i64::try_from(ordinal.saturating_mul(step))?
            .saturating_mul(1000)
            .saturating_add(500);
        extra.push(NewMessage {
            received_at,
            sender: hotkey_engine::mime::Address {
                name: Some(format!("Sparse Sender {ordinal}")),
                address: format!("sparse{ordinal}@example.test"),
            },
            subject: format!("Sparse label note #{ordinal}"),
            body: format!(
                "Synthetic sparse label message {ordinal} for quarterly schedule review."
            ),
            unread: index % 2 == 0,
            mailboxes: vec![sparse_label],
            provider_thread: Some(format!("gate-sparse-{ordinal}")),
            location: Some(RemoteLocation {
                scope: "gate-extra".into(),
                reference: format!("sparse-{ordinal}"),
            }),
            rfc_message_id: None,
            reply_headers: ReplyHeaders::default(),
        });
    }

    let large_body = "Synthetic large thread discussion update and review notes. ".repeat(36);
    for index in 0..LARGE_THREAD_MESSAGES {
        let ordinal = u64::from(index) + 1;
        let received_at =
            i64::try_from(base_messages.saturating_add(ordinal))?.saturating_mul(1000);
        extra.push(NewMessage {
            received_at,
            sender: hotkey_engine::mime::Address {
                name: Some(format!("Thread Participant {}", index % 12)),
                address: format!("participant{}@example.test", index % 12),
            },
            subject: "Re: Large thread storage gate benchmark".into(),
            body: format!("Message #{ordinal} in large thread.\n\n{large_body}"),
            unread: index % 2 == 0,
            mailboxes: vec![inbox],
            provider_thread: Some(LARGE_THREAD_REF.into()),
            location: Some(RemoteLocation {
                scope: "gate-extra".into(),
                reference: format!("large-thread-{ordinal}"),
            }),
            rfc_message_id: None,
            reply_headers: ReplyHeaders::default(),
        });
    }

    let ids = engine.add_messages(ACCOUNT, &extra).await?;
    let first_large_message = ids
        .get(SPARSE_LABEL_MESSAGES)
        .copied()
        .ok_or("large thread messages were not stored")?;
    let large_thread = engine
        .message(ACCOUNT, first_large_message)
        .await?
        .thread_id;
    Ok(StressFixtures {
        sparse_label,
        large_thread,
    })
}

#[test]
fn hardware_summary_reports_real_platform_details() {
    let summary = hardware_summary();
    let parts: Vec<&str> = summary.split(" | ").collect();
    assert_eq!(parts.len(), 3, "expected 'cpu | os | build': {summary:?}");
    assert!(
        parts.iter().all(|part| !part.trim().is_empty()),
        "hardware summary must not have empty fields: {summary:?}"
    );
    assert!(
        !summary.contains("unknown"),
        "hardware summary must not contain 'unknown': {summary:?}"
    );
    assert!(
        parts[2] == "debug build" || parts[2] == "release build",
        "unexpected build label: {summary:?}"
    );

    assert_eq!(
        parse_linux_cpu_model("processor\t: 0\nmodel name\t: Test CPU @ 3.10GHz\n"),
        Some("Test CPU @ 3.10GHz".to_owned())
    );
    assert_eq!(
        parse_linux_cpu_model("Hardware\t: BCM2835\nModel\t\t: Raspberry Pi 4\n"),
        Some("Raspberry Pi 4".to_owned())
    );
    assert_eq!(parse_linux_cpu_model("processor : 0\n"), None);

    assert_eq!(
        parse_lscpu_model(
            "Architecture:       aarch64\nBIOS Model name:    Board CPU @ 2.0GHz\nModel name:         Neoverse-N1\n"
        ),
        Some("Neoverse-N1".to_owned())
    );
    assert_eq!(parse_lscpu_model("Architecture: aarch64\n"), None);

    assert_eq!(
        parse_os_release_pretty_name("NAME=\"Ubuntu\"\nPRETTY_NAME=\"Ubuntu 26.04.1 LTS\"\n"),
        Some("Ubuntu 26.04.1 LTS".to_owned())
    );
    assert_eq!(
        parse_os_release_pretty_name("NAME=Alpine\nVERSION_ID=3.20\n"),
        Some("Alpine 3.20".to_owned())
    );
}

/// The search the gate measures: a page of 25 conversations of one account.
async fn search_conversations(
    engine: &Engine,
    text: &str,
) -> Result<ConversationSearchResults, hotkey_engine::Error> {
    engine
        .search_conversations(SearchScope::Account(ACCOUNT), text, 25, false, None)
        .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "opt-in measurement; see the module documentation"]
async fn measure_mixed_load() -> TestResult {
    let messages: u64 = std::env::var("HOTKEY_GATE_MESSAGES")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(20_000);
    let directory = unique_directory("measure");
    let _cleanup = RemoveOnDrop(directory.clone());
    let database = mail_database(&directory, ACCOUNT);
    let write_ahead_log = database.with_extension("sqlite-wal");
    let settings = SyncSettings {
        backfill_pages_per_pass: 10,
        ..gate_settings()
    };

    let engine = Arc::new(Engine::new(directory.clone()));
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let provider = Arc::new(BulkProvider::new(messages));
    let observer = Arc::new(|_: AccountId, _: SyncEvent| {});
    let started = Instant::now();
    engine
        .start_sync(
            ACCOUNT,
            Arc::clone(&provider) as Arc<dyn MailProvider>,
            settings,
            observer,
        )
        .await?;

    // The foreground: a person reading, searching and organizing while it imports.
    let (mut inbox, mut search, mut write) =
        (Samples::default(), Samples::default(), Samples::default());
    let (mut peak_log, mut peak_rss, mut iterations) = (0_u64, None::<u64>, 0_u32);
    let mut organized_unread = false;
    loop {
        let timer = Instant::now();
        let page = engine
            .conversation_page(INBOX, PageRequest::newest(50)?)
            .await?;
        inbox.record(timer);

        let timer = Instant::now();
        search_conversations(&engine, "report").await?;
        search.record(timer);

        if let Some(newest) = page.conversations.first() {
            organized_unread = !organized_unread;
            let command = MailCommand {
                target: MessageTarget {
                    account_id: ACCOUNT,
                    message_id: newest.latest.id,
                },
                change: Change::SetUnread(organized_unread),
            };
            let timer = Instant::now();
            // A durable save: acknowledged only once committed and queued.
            if matches!(engine.execute(command).await?, Outcome::Recorded { .. }) {
                write.record(timer);
            }
        }
        peak_log = peak_log.max(file_size(&write_ahead_log));
        if iterations % 50 == 0
            && let Some(rss) = resident_kilobytes()
        {
            peak_rss = Some(peak_rss.map_or(rss, |peak| peak.max(rss)));
        }
        if iterations == 200 {
            provider.deliver(50);
            engine.sync_now(ACCOUNT).await;
        }
        iterations += 1;
        let finished = engine.sync_coverage(ACCOUNT).await? == SyncCoverage::Complete
            && u64::from(engine.stored_message_count(ACCOUNT).await?) >= messages + 50;
        if finished || started.elapsed() > Duration::from_secs(3 * 60 * 60) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let import_seconds = started.elapsed().as_secs_f64();
    let imported = provider.count();
    // BulkProvider assigns message n to thread n / 3 (IDs start at 1).
    let imported_conversations = imported / 3 + 1;

    let before_shutdown = file_size(&database) + file_size(&write_ahead_log);
    engine.shutdown(Duration::from_secs(10)).await;
    let database_bytes = file_size(&database);
    let log_after_close = file_size(&write_ahead_log);

    // Cold start: a new process's first look at the stored mail.
    let relaunched = Engine::new(directory.clone());
    let timer = Instant::now();
    relaunched
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let opened = timer.elapsed();
    let timer = Instant::now();
    let first_page = relaunched
        .conversation_page(INBOX, PageRequest::newest(50)?)
        .await?;
    let cold_inbox = timer.elapsed();
    let timer = Instant::now();
    let found = search_conversations(&relaunched, "account_id").await?;
    let cold_search = timer.elapsed();
    let timer = Instant::now();
    search_conversations(&relaunched, "account_id").await?;
    let warm_search = timer.elapsed();

    let mut conversations = Samples::default();
    let mut older_conversations = Samples::default();
    let mut unread_counts = Samples::default();
    let mut completed_search = Samples::default();
    let mut selective_sender_search = Samples::default();
    for _ in 0..100 {
        let timer = Instant::now();
        let page = relaunched
            .conversation_page(INBOX, PageRequest::newest(50)?)
            .await?;
        assert_eq!(u64::from(page.total), imported_conversations);
        conversations.record(timer);
        let older = PagePosition::OlderThan(page.older.ok_or("an older page")?);
        let timer = Instant::now();
        relaunched
            .conversation_page(INBOX, PageRequest::new(older, 50)?)
            .await?;
        older_conversations.record(timer);
        let timer = Instant::now();
        relaunched.unread_counts(ACCOUNT).await?;
        unread_counts.record(timer);
        let timer = Instant::now();
        let search_page = search_conversations(&relaunched, "report").await?;
        completed_search.record(timer);
        assert!(
            !search_page.conversations.is_empty(),
            "common-word search on completed database must return matches"
        );
        let timer = Instant::now();
        let missing_sender =
            search_conversations(&relaunched, "report from:nobody@example.com").await?;
        selective_sender_search.record(timer);
        assert!(
            missing_sender.conversations.is_empty(),
            "nonexistent sender filter must return no matches"
        );
    }

    let stored_messages = u64::from(relaunched.stored_message_count(ACCOUNT).await?);
    let stress = seed_stress_shapes(&relaunched, imported).await?;
    let mut sparse_label_page = Samples::default();
    let mut large_thread_list = Samples::default();
    let mut large_thread_read = Samples::default();
    for _ in 0..100 {
        let timer = Instant::now();
        let sparse_page = relaunched
            .conversation_page(
                ConversationScope::Mailbox {
                    account: ACCOUNT,
                    mailbox: Some(stress.sparse_label),
                },
                PageRequest::newest(50)?,
            )
            .await?;
        sparse_label_page.record(timer);
        assert_eq!(sparse_page.conversations.len(), SPARSE_LABEL_MESSAGES);
        assert_eq!(usize::try_from(sparse_page.total)?, SPARSE_LABEL_MESSAGES);

        let timer = Instant::now();
        let inbox_page = relaunched
            .conversation_page(INBOX, PageRequest::newest(50)?)
            .await?;
        large_thread_list.record(timer);
        assert_eq!(u64::from(inbox_page.total), imported_conversations + 1);
        let top = inbox_page
            .conversations
            .first()
            .ok_or("expected large thread at top of Inbox")?;
        assert_eq!(top.thread_id, stress.large_thread);
        assert_eq!(top.message_count, LARGE_THREAD_MESSAGES);

        let timer = Instant::now();
        let thread = relaunched.thread(ACCOUNT, stress.large_thread).await?;
        large_thread_read.record(timer);
        assert_eq!(thread.len(), usize::try_from(LARGE_THREAD_MESSAGES)?);
    }

    println!("\n=== storage gate: mixed load ===");
    println!("hardware: {}", hardware_summary());
    println!(
        "sqlite: {}",
        sqlx::query_scalar::<_, String>("SELECT sqlite_version()")
            .fetch_one(&mut SqliteConnection::connect("sqlite::memory:").await?)
            .await?
    );
    println!("settings: {settings:?}");
    println!("messages: {imported} (50 arrived mid-import), foreground iterations: {iterations}");
    println!(
        "import: {import_seconds:.1}s = {:.0} messages/s",
        imported as f64 / import_seconds
    );
    println!("{}", inbox.summary("inbox page (50), during import"));
    println!(
        "{}",
        conversations.summary("conversation page (50), warm after reopen")
    );
    println!(
        "{}",
        older_conversations.summary("older conversation page (50), warm after reopen")
    );
    println!(
        "{}",
        unread_counts.summary("unread conversation counts, warm after reopen")
    );
    println!(
        "{}",
        sparse_label_page.summary("sparse label page (50), 8 msgs")
    );
    println!(
        "{}",
        large_thread_list.summary("inbox page w/ large thread (50)")
    );
    println!(
        "{}",
        large_thread_read.summary("large thread read (120 msgs)")
    );
    println!("{}", search.summary("search 'report' (25)"));
    println!(
        "{}",
        completed_search.summary("search 'report' (25), warm after reopen")
    );
    println!(
        "{}",
        selective_sender_search.summary("search 'report from:nobody' (25), warm")
    );
    println!("{}", write.summary("durable organize write"));
    println!(
        "storage: database {:.1} MiB ({:.0} bytes/message), peak log {:.1} MiB, log before close {:.1} MiB, after close {} bytes",
        database_bytes as f64 / 1_048_576.0,
        database_bytes as f64 / imported as f64,
        peak_log as f64 / 1_048_576.0,
        before_shutdown.saturating_sub(database_bytes) as f64 / 1_048_576.0,
        log_after_close
    );
    match peak_rss {
        Some(kb) => println!("peak resident memory: {:.0} MiB", kb as f64 / 1024.0),
        None => println!("peak resident memory: unavailable"),
    }
    println!(
        "cold start: open {:?}, first inbox page {:?}, first search {:?}, repeat search {:?} ({} found)",
        opened,
        cold_inbox,
        cold_search,
        warm_search,
        found.conversations.len()
    );
    println!("targets (provisional): inbox usable < 2000ms, key feedback < 50ms, search < 200ms");
    let misses = [
        ("cold inbox", cold_inbox.as_micros() > 2_000_000),
        ("inbox p95", inbox.percentile(95) > 50_000),
        ("write p95", write.percentile(95) > 50_000),
        ("search p95", search.percentile(95) > 200_000),
        (
            "completed search p95",
            completed_search.percentile(95) > 200_000,
        ),
    ];
    for (name, missed) in misses {
        println!("  {name}: {}", if missed { "MISSED" } else { "met" });
    }

    assert_eq!(stored_messages, imported, "every message was stored once");
    assert_eq!(
        u64::from(first_page.total),
        imported_conversations,
        "the Inbox lists every conversation"
    );
    assert_eq!(
        log_after_close, 0,
        "closing folds the log into the database"
    );
    assert!(
        !found.conversations.is_empty(),
        "code-like identifiers are searchable"
    );
    relaunched.shutdown(Duration::from_secs(10)).await;
    assert_database_is_sound(&database).await
}

/// Re-measures queries without repeating the durable import after a query-plan fix.
/// The directory must be a preserved synthetic BulkProvider gate dataset.
#[tokio::test]
#[ignore = "requires HOTKEY_GATE_ROOT pointing to a synthetic storage-gate database"]
async fn measure_completed_gate_queries() -> TestResult {
    let directory = PathBuf::from(std::env::var("HOTKEY_GATE_ROOT")?);
    if !directory.is_absolute() || !mail_database(&directory, ACCOUNT).is_file() {
        return Err(
            "HOTKEY_GATE_ROOT must be an absolute path to an existing synthetic gate dataset"
                .into(),
        );
    }
    let engine = Engine::new(directory.clone());
    let started = Instant::now();
    engine
        .open_account(ACCOUNT, profile("Gate", FULL_ACCESS))
        .await?;
    let opened = started.elapsed();
    let messages = engine.stored_message_count(ACCOUNT).await?;
    assert!(
        messages >= 100_000,
        "use the complete 100,000-message gate fixture"
    );
    assert_eq!(engine.sync_coverage(ACCOUNT).await?, SyncCoverage::Complete);
    let already_seeded = engine
        .mailboxes(ACCOUNT)
        .await?
        .iter()
        .any(|mailbox| mailbox.name == SPARSE_LABEL_NAME);
    let base_messages = if already_seeded {
        messages
            .checked_sub(STRESS_EXTRA_MESSAGES)
            .ok_or("seeded gate dataset has fewer messages than stress fixtures")?
    } else {
        messages
    };
    let started = Instant::now();
    let first = engine
        .conversation_page(INBOX, PageRequest::newest(50)?)
        .await?;
    let cold = started.elapsed();
    let expected_before_seed = if already_seeded {
        base_messages / 3 + 2
    } else {
        base_messages / 3 + 1
    };
    assert_eq!(first.total, expected_before_seed);
    let stress = seed_stress_shapes(&engine, u64::from(base_messages)).await?;
    let expected_inbox_conversations = base_messages / 3 + 2;
    let sparse_scope = ConversationScope::Mailbox {
        account: ACCOUNT,
        mailbox: Some(stress.sparse_label),
    };
    let (
        mut conversations,
        mut filtered,
        mut unread,
        mut search,
        mut selective_sender_search,
        mut sparse_label_page,
        mut large_thread_read,
    ) = (
        Samples::default(),
        Samples::default(),
        Samples::default(),
        Samples::default(),
        Samples::default(),
        Samples::default(),
        Samples::default(),
    );
    for _ in 0..100 {
        let started = Instant::now();
        let page = engine
            .conversation_page(INBOX, PageRequest::newest(50)?)
            .await?;
        conversations.record(started);
        assert_eq!(page.total, expected_inbox_conversations);
        let top = page
            .conversations
            .first()
            .ok_or("expected large thread at top of Inbox")?;
        assert_eq!(top.thread_id, stress.large_thread);
        assert_eq!(top.message_count, LARGE_THREAD_MESSAGES);

        let started = Instant::now();
        engine
            .conversation_page(INBOX, PageRequest::newest(50)?.unread_only(true))
            .await?;
        filtered.record(started);

        let started = Instant::now();
        assert!(!engine.unread_counts(ACCOUNT).await?.is_empty());
        unread.record(started);

        let started = Instant::now();
        assert!(
            !search_conversations(&engine, "report")
                .await?
                .conversations
                .is_empty()
        );
        search.record(started);

        let started = Instant::now();
        assert!(
            search_conversations(&engine, "report from:nobody@example.com")
                .await?
                .conversations
                .is_empty()
        );
        selective_sender_search.record(started);

        let started = Instant::now();
        let sparse_page = engine
            .conversation_page(sparse_scope, PageRequest::newest(50)?)
            .await?;
        sparse_label_page.record(started);
        assert_eq!(sparse_page.conversations.len(), SPARSE_LABEL_MESSAGES);
        assert_eq!(usize::try_from(sparse_page.total)?, SPARSE_LABEL_MESSAGES);

        let started = Instant::now();
        let thread = engine.thread(ACCOUNT, stress.large_thread).await?;
        large_thread_read.record(started);
        assert_eq!(thread.len(), usize::try_from(LARGE_THREAD_MESSAGES)?);
    }
    engine.shutdown(Duration::from_secs(10)).await;
    assert_database_is_sound(&mail_database(&directory, ACCOUNT)).await?;
    println!("hardware: {}", hardware_summary());
    println!(
        "synthetic messages={base_messages} (+{STRESS_EXTRA_MESSAGES} stress) conversations={expected_inbox_conversations} open={opened:?} first_page={cold:?}"
    );
    println!("{}", conversations.summary("conversation page (50)"));
    println!("{}", filtered.summary("unread conversation page (50)"));
    println!("{}", unread.summary("unread conversation counts"));
    println!(
        "{}",
        sparse_label_page.summary("sparse label page (50), 8 msgs")
    );
    println!(
        "{}",
        large_thread_read.summary("large thread read (120 msgs)")
    );
    println!("{}", search.summary("search report (25)"));
    println!(
        "{}",
        selective_sender_search.summary("search 'report from:nobody' (25)")
    );
    Ok(())
}
