//! Transport for the persistent "needs attention" indicator: failed organizing
//! changes and failed or uncertain sends, counted by the engine per account.
use std::sync::Arc;

use hotkey_engine::Engine;
use hotkey_mail::MailRuntime;
use serde::Serialize;
use specta::Type;
use tauri::State;

use crate::commands::CommandError;

/// Work of one account that is stuck until the person decides.
#[derive(Debug, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AccountAttention {
    account_id: u32,
    /// Organizing changes the provider refused: retry or discard.
    failed_operations: u32,
    /// Messages the provider refused. Nothing was sent.
    failed_messages: u32,
    /// Messages that may or may not have been sent.
    uncertain_messages: u32,
}

/// The accounts that have work waiting on the person; accounts with none are
/// omitted. An account whose mail cannot be read is omitted too: its own
/// "unavailable" state explains that.
async fn accounts_needing_attention(engine: &Engine) -> Vec<AccountAttention> {
    let mut accounts = Vec::new();
    for account in engine.accounts() {
        let Ok(needs) = engine.needs_attention(account.id).await else {
            continue;
        };
        if needs.total() == 0 {
            continue;
        }
        accounts.push(AccountAttention {
            account_id: account.id.0,
            failed_operations: needs.failed_operations,
            failed_messages: needs.failed_messages,
            uncertain_messages: needs.uncertain_messages,
        });
    }
    accounts
}

/// Reads local databases only.
#[tauri::command]
#[specta::specta]
pub async fn needs_attention(
    mail: State<'_, Arc<MailRuntime>>,
) -> Result<Vec<AccountAttention>, CommandError> {
    let engine = mail.engine();
    Ok(accounts_needing_attention(engine).await)
}

#[cfg(test)]
mod tests {
    use hotkey_engine::AccountId;

    use super::*;

    #[tokio::test]
    async fn accounts_without_stuck_work_are_omitted() -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 2), (2, 0)]).await?;

        assert_eq!(accounts_needing_attention(&mail.engine).await, []);
        Ok(())
    }

    #[tokio::test]
    async fn a_closed_account_is_skipped_instead_of_failing_the_indicator()
    -> Result<(), Box<dyn std::error::Error>> {
        let mail = crate::test_mail::engine_with_mail(&[(1, 1)]).await?;
        mail.engine.remove_account(AccountId(1)).await?;

        assert_eq!(accounts_needing_attention(&mail.engine).await, []);
        Ok(())
    }
}
