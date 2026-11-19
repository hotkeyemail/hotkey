//! Creating, renaming and deleting labels.
//!
//! Unlike organizing a message, these are not queued: the provider decides whether
//! a name is acceptable, so each call asks it first and changes local state only
//! once it agrees. A failure therefore changes nothing and can simply be retried.
//! Only labels (mailboxes without a role) can be changed; the provider's own
//! mailboxes such as Inbox or Spam cannot.
use std::sync::Arc;

use crate::provider::{MailProvider, ProviderError};
use crate::{AccountId, Engine, Error, MailboxId};

/// Gmail's longest label name; other providers accept at least as much.
const MAX_LABEL_NAME_CHARS: usize = 225;

/// The name as stored: trimmed, and not empty, overlong or containing control
/// characters.
fn clean_label_name(name: &str) -> Result<&str, Error> {
    let name = name.trim();
    let invalid = name.is_empty()
        || name.chars().count() > MAX_LABEL_NAME_CHARS
        || name.chars().any(char::is_control);
    if invalid {
        return Err(Error::LabelRejected);
    }
    Ok(name)
}

fn provider_failure(error: ProviderError) -> Error {
    match error {
        ProviderError::Failed => Error::LabelRejected,
        _ => Error::ProviderUnavailable,
    }
}

impl Engine {
    /// The provider of an account that manages labels, when it is connected.
    async fn label_provider(&self, account: AccountId) -> Result<Arc<dyn MailProvider>, Error> {
        let open = self.find_account(account)?;
        if !open.account.capabilities.multi_membership {
            return Err(Error::OrganizeUnavailable);
        }
        let provider = self
            .workers
            .lock()
            .await
            .get(&account)
            .map(|worker| worker.provider())
            .ok_or(Error::ProviderUnavailable)?;
        if !provider.supports_label_management() {
            return Err(Error::OrganizeUnavailable);
        }
        Ok(provider)
    }

    /// Creates a label and returns its ID.
    ///
    /// # Errors
    /// `LabelRejected` for an unusable or taken name, `OrganizeUnavailable` when the
    /// account has no labels to manage, `ProviderUnavailable` when the provider
    /// cannot be reached, `UnknownAccount` or `SourceUnavailable`.
    pub async fn create_label(&self, account: AccountId, name: &str) -> Result<MailboxId, Error> {
        let name = clean_label_name(name)?;
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider = self.label_provider(account).await?;
        if store.label_name_taken(name, None).await? {
            return Err(Error::LabelRejected);
        }
        let created = provider
            .create_label(name)
            .await
            .map_err(provider_failure)?;
        Ok(store.add_label(&created.name, &created.reference).await?)
    }

    /// Renames a label.
    ///
    /// # Errors
    /// As [`Engine::create_label`], and `MailboxNotFound` when `mailbox` is not one
    /// of the account's labels.
    pub async fn rename_label(
        &self,
        account: AccountId,
        mailbox: MailboxId,
        name: &str,
    ) -> Result<(), Error> {
        let name = clean_label_name(name)?;
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider = self.label_provider(account).await?;
        let reference = store
            .label_reference(mailbox)
            .await?
            .ok_or(Error::MailboxNotFound)?;
        if store.label_name_taken(name, Some(mailbox)).await? {
            return Err(Error::LabelRejected);
        }
        provider
            .rename_label(&reference, name)
            .await
            .map_err(provider_failure)?;
        Ok(store.rename_label(mailbox, name).await?)
    }

    /// Deletes a label. Messages that carried it are kept.
    ///
    /// # Errors
    /// As [`Engine::rename_label`], without the name checks.
    pub async fn delete_label(&self, account: AccountId, mailbox: MailboxId) -> Result<(), Error> {
        let store = self.find_account(account)?.store_or_unavailable()?;
        let provider = self.label_provider(account).await?;
        let reference = store
            .label_reference(mailbox)
            .await?
            .ok_or(Error::MailboxNotFound)?;
        provider
            .delete_label(&reference)
            .await
            .map_err(provider_failure)?;
        Ok(store.delete_label(mailbox).await?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_checked() {
        assert_eq!(clean_label_name("  Receipts "), Ok("Receipts"));
        assert_eq!(clean_label_name("   "), Err(Error::LabelRejected));
        assert_eq!(clean_label_name("a\nb"), Err(Error::LabelRejected));
        assert_eq!(
            clean_label_name(&"x".repeat(MAX_LABEL_NAME_CHARS + 1)),
            Err(Error::LabelRejected)
        );
        assert!(clean_label_name(&"x".repeat(MAX_LABEL_NAME_CHARS)).is_ok());
    }
}
