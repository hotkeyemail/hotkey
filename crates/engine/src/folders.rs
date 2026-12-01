//! Creating, renaming and deleting the person's own folders.
//!
//! A folder is a Gmail label or an IMAP folder; the interface never needs to know which. Unlike
//! organizing a message, these are not queued: the provider decides whether a name is acceptable,
//! so each call asks it first and changes local state only once it agrees. A failure therefore
//! changes nothing and can simply be retried. Only folders without a role can be changed; the
//! provider's own mailboxes such as Inbox or Spam cannot.
//!
//! Deleting a folder never deletes mail. A provider with labels takes the label off its messages.
//! A provider where each message lives in one folder moves them to its Archive first (the adapter
//! does that remotely, and the local mailbox membership follows once the provider agrees).
use std::sync::Arc;

use crate::provider::{MailProvider, ProviderError};
use crate::{AccountId, Engine, Error, MailboxId, Role};

/// Gmail's longest label name; other providers accept at least as much.
const MAX_FOLDER_NAME_CHARS: usize = 225;

/// The name as stored: trimmed, and not empty, overlong or containing control
/// characters.
fn clean_folder_name(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    let invalid = name.is_empty()
        || name.chars().count() > MAX_FOLDER_NAME_CHARS
        || name.chars().any(char::is_control);
    if invalid {
        return Err(Error::FolderRejected);
    }
    Ok(name)
}

fn provider_failure(error: ProviderError) -> Error {
    match error {
        ProviderError::Failed => Error::FolderRejected,
        _ => Error::ProviderUnavailable,
    }
}

impl Engine {
    /// The provider of an account that manages folders, when it is connected.
    async fn folder_provider(&self, account: AccountId) -> Result<Arc<dyn MailProvider>, Error> {
        self.find_account(account)?;
        let provider = self
            .workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.provider())
            .ok_or(Error::ProviderUnavailable)?;
        if !provider.supports_folder_management() {
            return Err(Error::OrganizeUnavailable);
        }
        Ok(provider)
    }

    /// Creates a label and returns its ID.
    ///
    /// # Errors
    /// `FolderRejected` for an unusable or taken name, `OrganizeUnavailable` when the
    /// account has no labels to manage, `ProviderUnavailable` when the provider
    /// cannot be reached, `UnknownAccount` or `SourceUnavailable`.
    pub async fn create_folder(&self, account: AccountId, name: &str) -> Result<MailboxId, Error> {
        let name = clean_folder_name(name)?;
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider = self.folder_provider(account).await?;
        if store.folder_name_taken(name, None).await? {
            return Err(Error::FolderRejected);
        }
        let created = provider
            .create_folder(name)
            .await
            .map_err(provider_failure)?;
        Ok(store.add_label(&created.name, &created.reference).await?)
    }

    /// Renames a label.
    ///
    /// # Errors
    /// As [`Engine::create_folder`], and `MailboxNotFound` when `mailbox` is not one
    /// of the account's labels.
    pub async fn rename_folder(
        &self,
        account: AccountId,
        mailbox: MailboxId,
        name: &str,
    ) -> Result<(), Error> {
        let name = clean_folder_name(name)?;
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider = self.folder_provider(account).await?;
        let synchronization = store.synchronization.lock().await;
        let reference = store
            .folder_reference(mailbox)
            .await?
            .ok_or(Error::MailboxNotFound)?;
        if store.folder_name_taken(name, Some(mailbox)).await? {
            return Err(Error::FolderRejected);
        }
        let renamed = provider
            .rename_folder(&reference, name)
            .await
            .map_err(provider_failure)?;
        let renamed = store
            .rename_folder(mailbox, &renamed.name, &renamed.reference)
            .await;
        drop(synchronization);
        Ok(renamed?)
    }

    /// Deletes a folder. Its messages are kept: on a provider with labels they only lose the
    /// label, and on a provider with one folder per message they move to the Archive.
    /// The provider's report of moved copies is stored before the local folder is removed,
    /// so retrying a deletion whose local step failed still records where each copy went.
    ///
    /// # Errors
    /// As [`Engine::rename_folder`], without the name checks, and `FolderRejected` when a
    /// one-folder-per-message account has no Archive to keep the messages in.
    pub async fn delete_folder(&self, account: AccountId, mailbox: MailboxId) -> Result<(), Error> {
        let open = self.find_account(account)?;
        let store = open.store_or_unavailable()?;
        let provider = self.folder_provider(account).await?;
        let synchronization = store.synchronization.lock().await;
        let reference = store
            .folder_reference(mailbox)
            .await?
            .ok_or(Error::MailboxNotFound)?;
        let keep_in = if open.account.capabilities.multi_membership {
            None
        } else {
            let archive = store
                .mailboxes()
                .await?
                .into_iter()
                .find(|candidate| candidate.role == Some(Role::Archive))
                .ok_or(Error::FolderRejected)?;
            Some(archive.id)
        };
        // Persist what this call moved before the deletion can fail: the
        // provider reports its moves only once.
        let moved = provider
            .drain_folder(&reference)
            .await
            .map_err(provider_failure)?;
        store.record_folder_relocations(mailbox, &moved).await?;
        let deleted = provider
            .delete_folder(&reference)
            .await
            .map_err(provider_failure)?;
        let removed = store
            .delete_folder_relocated(mailbox, keep_in, &deleted.relocated)
            .await;
        drop(synchronization);
        Ok(removed?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(clean_folder_name("  Receipts "), Ok("Receipts"));
        assert_eq!(clean_folder_name("   "), Err(Error::FolderRejected));
        assert_eq!(clean_folder_name("a\nb"), Err(Error::FolderRejected));
        assert_eq!(
            clean_folder_name(&"x".repeat(MAX_FOLDER_NAME_CHARS + 1)),
            Err(Error::FolderRejected)
        );
        assert!(clean_folder_name(&"x".repeat(MAX_FOLDER_NAME_CHARS)).is_ok());
    }
}
