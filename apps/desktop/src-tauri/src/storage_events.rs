//! Transport for what the engine reports about an account's local storage: search
//! index rebuild progress, and an account whose database could not be opened. No
//! message content crosses these events.
use hotkey_engine::{Engine, StorageEvent, StorageProblem};
use serde::{Deserialize, Serialize};
use specta::Type;

/// Why an account's mail database is not usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StorageIssue {
    /// A schema migration failed. Nothing was changed or lost, nothing is saved for
    /// this account, and the next launch tries again.
    #[serde(rename_all = "camelCase")]
    MigrationFailed {
        backup_kept: bool,
    },
    Unavailable,
}

impl From<StorageProblem> for StorageIssue {
    fn from(problem: StorageProblem) -> Self {
        match problem {
            StorageProblem::MigrationFailed { backup_kept } => {
                Self::MigrationFailed { backup_kept }
            }
            StorageProblem::Unavailable => Self::Unavailable,
        }
    }
}

/// A change in one account's storage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum StorageChange {
    /// `rebuilt` of `total` messages are in the new search index. Search keeps using
    /// the old index until the rebuild finishes.
    #[serde(rename_all = "camelCase")]
    SearchIndexRebuilding {
        rebuilt: u32,
        total: u32,
    },
    SearchIndexRebuilt,
    SearchIndexRebuildFailed,
    #[serde(rename_all = "camelCase")]
    AccountUnavailable {
        issue: StorageIssue,
    },
}

/// An account's storage changed.
#[derive(Debug, Clone, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct StorageChanged {
    account_id: u32,
    change: StorageChange,
}

impl tauri_specta::Event for StorageChanged {
    const NAME: &'static str = "storage-changed";
}

impl From<StorageEvent> for StorageChanged {
    fn from(event: StorageEvent) -> Self {
        let (account, change) = match event {
            StorageEvent::AccountUnavailable { account, problem } => (
                account,
                StorageChange::AccountUnavailable {
                    issue: problem.into(),
                },
            ),
            StorageEvent::SearchIndexRebuilding {
                account,
                rebuilt,
                total,
            } => (
                account,
                StorageChange::SearchIndexRebuilding { rebuilt, total },
            ),
            StorageEvent::SearchIndexRebuilt { account } => {
                (account, StorageChange::SearchIndexRebuilt)
            }
            StorageEvent::SearchIndexRebuildFailed { account } => {
                (account, StorageChange::SearchIndexRebuildFailed)
            }
        };
        Self {
            account_id: account.0,
            change,
        }
    }
}

/// Emits the engine's storage events to the webview. Accounts that failed to open
/// before this started are read with the account list instead (`storage_issue`).
pub fn forward_storage_events(app: tauri::AppHandle, engine: &Engine) {
    use tauri_specta::Event;
    let mut receiver = engine.subscribe_storage_events();
    tauri::async_runtime::spawn(async move {
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    let _ = StorageChanged::from(event).emit(&app);
                }
                // A slow webview missed some progress; the next event catches up.
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use hotkey_engine::AccountId;

    #[test]
    fn engine_events_map_to_account_scoped_changes() {
        let progress = StorageChanged::from(StorageEvent::SearchIndexRebuilding {
            account: AccountId(4),
            rebuilt: 10,
            total: 40,
        });
        assert_eq!(progress.account_id, 4);
        assert_eq!(
            progress.change,
            StorageChange::SearchIndexRebuilding {
                rebuilt: 10,
                total: 40
            }
        );
        let failed = StorageChanged::from(StorageEvent::AccountUnavailable {
            account: AccountId(2),
            problem: StorageProblem::MigrationFailed { backup_kept: true },
        });
        assert_eq!(
            failed.change,
            StorageChange::AccountUnavailable {
                issue: StorageIssue::MigrationFailed { backup_kept: true }
            }
        );
    }

    #[test]
    fn the_wire_shape_is_tagged_and_camel_case() -> Result<(), serde_json::Error> {
        let json = serde_json::to_string(&StorageChange::AccountUnavailable {
            issue: StorageIssue::MigrationFailed { backup_kept: false },
        })?;
        assert_eq!(
            json,
            r#"{"kind":"accountUnavailable","issue":{"kind":"migrationFailed","backupKept":false}}"#
        );
        Ok(())
    }
}
