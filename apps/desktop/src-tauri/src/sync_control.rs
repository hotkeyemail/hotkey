//! Transport for an account's synchronization detail and controls. The engine owns
//! the state; this only reports it and forwards the person's requests.
use std::sync::Arc;

use hotkey_engine::budget::Lane;
use hotkey_engine::{AccountId, Engine, Error};
use hotkey_mail::MailRuntime;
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
    notification_channel: Option<NotificationChannel>,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum NotificationChannel {
    Polling,
    Notified,
}

impl From<hotkey_engine::ChannelMode> for NotificationChannel {
    fn from(mode: hotkey_engine::ChannelMode) -> Self {
        match mode {
            hotkey_engine::ChannelMode::Polling => Self::Polling,
            hotkey_engine::ChannelMode::Notified => Self::Notified,
        }
    }
}

/// Numeric, per-account adapter counters since the worker started.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RequestMetrics {
    requests: u32,
    estimated_quota_units: u32,
    throttled: u32,
    backoff_ms: u32,
    /// Time requests spent waiting for the account's request budget.
    budget_wait_ms: u32,
    latency_p50_ms: u32,
    latency_p95_ms: u32,
    /// The requests and budget wait of each lane of work.
    lanes: LaneBreakdown,
}

/// What the three lanes of the request budget have done: the person's own work,
/// keeping up with the provider, and downloading history.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LaneBreakdown {
    foreground: LaneMetrics,
    incremental: LaneMetrics,
    backfill: LaneMetrics,
}

#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct LaneMetrics {
    requests: u32,
    estimated_quota_units: u32,
    budget_wait_ms: u32,
}

impl From<hotkey_engine::provider::LaneMetrics> for LaneMetrics {
    fn from(lane: hotkey_engine::provider::LaneMetrics) -> Self {
        Self {
            requests: lane.requests,
            estimated_quota_units: lane.quota_units,
            budget_wait_ms: lane.budget_wait_ms,
        }
    }
}

async fn snapshot(engine: &Engine, account: AccountId) -> Result<SyncSnapshot, Error> {
    let metrics = engine.request_metrics(account).await;
    Ok(SyncSnapshot {
        coverage: engine.sync_coverage(account).await?.into(),
        notification_channel: engine.notification_mode(account).await.map(Into::into),
        stored_messages: engine.stored_message_count(account).await?,
        downloads_paused: engine.backfill_paused(account).await,
        request_metrics: RequestMetrics {
            requests: metrics.requests,
            estimated_quota_units: metrics.quota_units,
            throttled: metrics.throttled,
            backoff_ms: metrics.backoff_ms,
            budget_wait_ms: metrics.budget_wait_ms,
            latency_p50_ms: metrics.latency_p50_ms,
            latency_p95_ms: metrics.latency_p95_ms,
            lanes: LaneBreakdown {
                foreground: metrics.lanes[Lane::Foreground.index()].into(),
                incremental: metrics.lanes[Lane::Incremental.index()].into(),
                backfill: metrics.lanes[Lane::Backfill.index()].into(),
            },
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

/// What an account's stored mail adds up to.
#[derive(Debug, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountStats {
    /// Messages stored on this device.
    received: u32,
    /// Messages in the Sent mailbox.
    sent: u32,
    /// Messages the provider's spam filter put in Spam.
    spam_caught: u32,
}

/// Counts of the account's stored mail, for the account details. Reads the local database only.
#[tauri::command]
#[specta::specta]
pub async fn account_stats(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<AccountStats, CommandError> {
    let engine = mail.engine();
    let account = AccountId(account_id);
    ensure_account_exists(engine, account)?;
    let stats = engine.account_stats(account).await?;
    Ok(AccountStats {
        received: stats.received,
        sent: stats.sent,
        spam_caught: stats.spam_caught,
    })
}

/// Reads the local database only; it never contacts the provider.
#[tauri::command]
#[specta::specta]
pub async fn sync_snapshot(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<SyncSnapshot, CommandError> {
    let engine = mail.engine();
    Ok(snapshot(engine, AccountId(account_id)).await?)
}

/// Asks the account's worker to check for mail now instead of waiting.
#[tauri::command]
#[specta::specta]
pub async fn sync_account_now(
    account_id: u32,
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let account = AccountId(account_id);
    ensure_account_exists(engine, account)?;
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
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<(), CommandError> {
    let engine = mail.engine();
    let account = AccountId(account_id);
    ensure_account_exists(engine, account)?;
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
        assert!(snapshot.notification_channel.is_none());
        assert!(!snapshot.downloads_paused, "no worker holds anything back");
        // No adapter is connected, so nothing has been counted in any lane.
        assert_eq!(snapshot.request_metrics.budget_wait_ms, 0);
        assert_eq!(snapshot.request_metrics.lanes.backfill.requests, 0);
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
