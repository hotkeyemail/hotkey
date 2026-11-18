//! The OS credential store: the macOS Keychain, Windows Credential Manager or the
//! Linux Secret Service, chosen by `keyring` for the current platform.
//!
//! Entries are keyed by the application's account ID. Failures are reported as
//! [`CredentialStoreError`] without the OS error text, which may name accounts.
use hotkey_engine::AccountId;
use keyring::Error as KeyringError;

use super::credentials::{CredentialStore, CredentialStoreError, Secret};

pub struct KeychainCredentialStore {
    /// Namespaces this application's entries, so they never collide with other
    /// software or with test runs.
    service: String,
}

impl KeychainCredentialStore {
    pub fn new(service: impl Into<String>) -> Self {
        Self {
            service: service.into(),
        }
    }

    fn entry(&self, account: AccountId) -> Result<keyring::Entry, CredentialStoreError> {
        let user = format!("account-{}", account.0);
        keyring::Entry::new(&self.service, &user).map_err(|_| CredentialStoreError)
    }
}

impl CredentialStore for KeychainCredentialStore {
    fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError> {
        match self.entry(account)?.get_secret() {
            Ok(bytes) => Ok(Some(Secret::new(bytes))),
            Err(KeyringError::NoEntry) => Ok(None),
            Err(_) => Err(CredentialStoreError),
        }
    }

    fn write(&self, account: AccountId, secret: &Secret) -> Result<(), CredentialStoreError> {
        self.entry(account)?
            .set_secret(secret.expose())
            .map_err(|_| CredentialStoreError)
    }

    fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError> {
        match self.entry(account)?.delete_credential() {
            Ok(()) | Err(KeyringError::NoEntry) => Ok(()),
            Err(_) => Err(CredentialStoreError),
        }
    }
}

/// These tests use the machine's real credential store, so they are opt-in:
/// `cargo test -p hotkey-desktop keychain -- --ignored`. Each run uses its own
/// service name and removes what it created.
#[cfg(test)]
mod tests {
    use super::*;

    struct TemporaryStore(KeychainCredentialStore);

    impl TemporaryStore {
        fn new(label: &str) -> Self {
            Self(KeychainCredentialStore::new(format!(
                "dev.hotkey.desktop.test-{label}-{}",
                std::process::id()
            )))
        }
    }

    impl Drop for TemporaryStore {
        fn drop(&mut self) {
            for account in 1..=2 {
                let _ = self.0.delete(AccountId(account));
            }
        }
    }

    #[test]
    #[ignore = "uses the real OS credential store"]
    fn secrets_round_trip_and_are_replaced_and_deleted() -> Result<(), CredentialStoreError> {
        let store = TemporaryStore::new("round-trip");
        let account = AccountId(1);

        assert!(store.0.read(account)?.is_none());
        store.0.write(account, &Secret::new(b"first".to_vec()))?;
        store.0.write(account, &Secret::new(b"second".to_vec()))?;
        let stored = store.0.read(account)?.ok_or(CredentialStoreError)?;
        assert_eq!(stored.expose(), b"second");

        store.0.delete(account)?;
        assert!(store.0.read(account)?.is_none());
        Ok(())
    }

    #[test]
    #[ignore = "uses the real OS credential store"]
    fn accounts_have_separate_entries_and_deleting_a_missing_entry_succeeds()
    -> Result<(), CredentialStoreError> {
        let store = TemporaryStore::new("separate");

        store.0.write(AccountId(1), &Secret::new(b"one".to_vec()))?;
        store.0.write(AccountId(2), &Secret::new(b"two".to_vec()))?;
        store.0.delete(AccountId(1))?;
        store.0.delete(AccountId(1))?;

        assert!(store.0.read(AccountId(1))?.is_none());
        let remaining = store.0.read(AccountId(2))?.ok_or(CredentialStoreError)?;
        assert_eq!(remaining.expose(), b"two");
        Ok(())
    }
}
