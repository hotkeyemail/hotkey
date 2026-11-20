//! A credential store for debug builds: one file per account in an
//! application-owned folder, readable only by the current user.
//!
//! Debug builds are unsigned, so every rebuild looks like a new application to the
//! macOS Keychain, which then asks for the login password on each access. This
//! store avoids that during development. It is **not** encrypted: it holds
//! development tokens in plain files. Release builds never use it (see `lib.rs`).
//! Writes are atomic and durable: a temporary file is flushed, then renamed.
use std::{
    fs,
    io::{self, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::PathBuf,
};

use hotkey_engine::AccountId;

use super::credentials::{CredentialStore, CredentialStoreError, Secret};

/// Owner read/write only.
const OWNER_ONLY: u32 = 0o600;
const OWNER_ONLY_DIRECTORY: u32 = 0o700;

pub struct DevelopmentCredentialStore {
    directory: PathBuf,
}

impl DevelopmentCredentialStore {
    /// Stores credentials in `directory`, an application-owned folder.
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }

    fn path(&self, account: AccountId) -> PathBuf {
        self.directory.join(format!("account-{}", account.0))
    }

    fn prepare_directory(&self) -> io::Result<()> {
        fs::create_dir_all(&self.directory)?;
        fs::set_permissions(
            &self.directory,
            fs::Permissions::from_mode(OWNER_ONLY_DIRECTORY),
        )
    }

    fn write_atomically(&self, account: AccountId, secret: &Secret) -> io::Result<()> {
        self.prepare_directory()?;
        let destination = self.path(account);
        let temporary = destination.with_extension("tmp");
        {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(OWNER_ONLY)
                .open(&temporary)?;
            file.write_all(secret.expose())?;
            file.sync_all()?;
        }
        fs::rename(&temporary, &destination)?;
        // Make the rename itself durable.
        fs::File::open(&self.directory)?.sync_all()
    }
}

impl CredentialStore for DevelopmentCredentialStore {
    fn read(&self, account: AccountId) -> Result<Option<Secret>, CredentialStoreError> {
        match fs::read(self.path(account)) {
            Ok(bytes) => Ok(Some(Secret::new(bytes))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(_) => Err(CredentialStoreError),
        }
    }

    fn write(&self, account: AccountId, secret: &Secret) -> Result<(), CredentialStoreError> {
        self.write_atomically(account, secret)
            .map_err(|_| CredentialStoreError)
    }

    fn delete(&self, account: AccountId) -> Result<(), CredentialStoreError> {
        match fs::remove_file(self.path(account)) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err(CredentialStoreError),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DisposableDirectory(PathBuf);

    impl Drop for DisposableDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn secrets_round_trip_privately_and_deleting_twice_succeeds()
    -> Result<(), Box<dyn std::error::Error>> {
        let directory = DisposableDirectory(std::env::temp_dir().join(format!(
            "hotkey-development-credentials-{}",
            std::process::id()
        )));
        let store = DevelopmentCredentialStore::new(directory.0.join("credentials"));
        let account = AccountId(7);
        assert!(store.read(account)?.is_none());

        store.write(account, &Secret::new(b"first".to_vec()))?;
        store.write(account, &Secret::new(b"second".to_vec()))?;

        let stored = store.read(account)?.ok_or("stored secret")?;
        assert_eq!(stored.expose(), b"second");
        let mode = fs::metadata(store.path(account))?.permissions().mode();
        assert_eq!(mode & 0o777, OWNER_ONLY, "only the owner may read it");
        assert!(store.read(AccountId(8))?.is_none(), "accounts are separate");

        store.delete(account)?;
        store.delete(account)?;
        assert!(store.read(account)?.is_none());
        Ok(())
    }
}
