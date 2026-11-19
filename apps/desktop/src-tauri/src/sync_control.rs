//! Transport for an account's synchronization detail and controls. The engine owns
//! the state; this only reports it and forwards the person's requests.
use std::sync::Arc;

use hotkey_engine::{AccountId, Engine, Error};
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::commands::{CommandError, MailCoverage};

/// How far the account's mail has been downloaded. What the worker is doing right
/// now, and when it last finished, arrive with the account status.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct SyncSnapshot {
    coverage: MailCoverage,
    /// Messages stored on this device. The provider does not say how many remain,
    /// so this is a count, not a fraction.
    stored_messages: u32,
    /// The person paused downloading recent and older mail.
    downloads_paused: bool,
    request_metrics: RequestMetrics,
}

/// Numeric, per-account adapter counters since the worker started.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RequestMetrics {
    requests: u32,
    estimated_quota_units: u32,
    throttled: u32,
    backoff_ms: u32,
    latency_p50_ms: u32,
    latency_p95_ms: u32,
}

async fn snapshot(engine: &Engine, account: AccountId) -> Result<SyncSnapshot, Error> {
    let metrics = engine.request_metrics(account).await;
    Ok(SyncSnapshot {
        coverage: engine.sync_coverage(account).await?.into(),
        stored_messages: engine.stored_message_count(account).await?,
        downloads_paused: engine.backfill_paused(account).await,
        request_metrics: RequestMetrics {
            requests: metrics.requests,
            estimated_quota_units: metrics.quota_units,
            throttled: metrics.throttled,
            backoff_ms: metrics.backoff_ms,
            latency_p50_ms: metrics.latency_p50_ms,
            latency_p95_ms: metrics.latency_p95_ms,
        },
    })
}

/// Fails for an account the engine does not know, so a stale request is reported
/// instead of silently doing nothing.
fn ensure_account_exists(engine: &Engine, account: AccountId) -> Result<(), CommandError> {
    if engine.accounts().iter().any(|known| known.id == account) {
        return Ok(());
    }
    Err(CommandError::UnknownAccount)
}

/// Reads the local database only; it never contacts the provider.
#[tauri::command]
#[specta::specta]
pub async fn sync_snapshot(
    account_id: u32,
    engine: State<'_, Arc<Engine>>,
) -> Result<SyncSnapshot, CommandError> {
    Ok(snapshot(&engine, AccountId(account_id)).await?)
}

/// Asks the account's worker to check for mail now instead of waiting.
#[tauri::command]
#[specta::specta]
pub async fn sync_account_now(
    account_id: u32,
    engine: State<'_, Arc<Engine>>,
) -> Result<(), CommandError> {
    let account = AccountId(account_id);
    ensure_account_exists(&engine, account)?;
    engine.sync_now(account).await;
    Ok(())
}

/// Pauses or resumes downloading recent and older mail. New mail and queued changes
/// keep syncing while paused.
#[tauri::command]
#[specta::specta]
pub async fn set_downloads_paused(
    account_id: u32,
    paused: bool,
    engine: State<'_, Arc<Engine>>,
) -> Result<(), CommandError> {
    let account = AccountId(account_id);
    ensure_account_exists(&engine, account)?;
    engine.set_backfill_paused(account, paused).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_snapshot_reports_stored_mail_and_no_pause()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 3)]).await?;

        let snapshot = snapshot(&mail.engine, AccountId(1)).await?;

        assert_eq!(snapshot.stored_messages, 3);
        assert!(!snapshot.downloads_paused, "no worker holds anything back");
        Ok(())
    }

    #[tokio::test]
    async fn controls_reject_an_unknown_account_and_snapshots_report_it()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 0)]).await?;

        assert!(ensure_account_exists(&mail.engine, AccountId(1)).is_ok());
        assert!(matches!(
            ensure_account_exists(&mail.engine, AccountId(9)),
            Err(CommandError::UnknownAccount)
        ));
        assert!(snapshot(&mail.engine, AccountId(9)).await.is_err());
        Ok(())
    }
}
