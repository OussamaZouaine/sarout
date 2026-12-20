use std::path::Path;

use crate::crypto::KdfParams;
use crate::error::{Error, Result};
use crate::keystore::SecretKeyStore;
use crate::secret_key::SecretKey;
use crate::vault::{LockedVault, UnlockedVault};

pub const MIN_MASTER_PASSWORD_CHARS: usize = 8;
pub const DEFAULT_VAULT_NAME: &str = "Personal";

pub fn check_master_password(password: &str) -> Result<()> {
    if password.chars().count() < MIN_MASTER_PASSWORD_CHARS {
        return Err(Error::WeakPassword);
    }
    Ok(())
}

/// Creates the vault file at `path` with one vault named [`DEFAULT_VAULT_NAME`]. Reuses the Secret
/// Key in `key_store`, or generates and saves a new one. Returns the key for the emergency kit.
pub fn create_account(
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(UnlockedVault, SecretKey)> {
    check_master_password(password)?;
    // Fails fast before the slow KDF; LockedVault::create still refuses to overwrite.
    if path.exists() {
        return Err(Error::AlreadyExists);
    }
    // The key is stored before the vault is created: the other order could leave a vault whose key
    // was never saved.
    let secret_key = match key_store.load()? {
        Some(key) => key,
        None => {
            let key = SecretKey::generate()?;
            key_store.save(&key)?;
            key
        }
    };
    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let vault = LockedVault::create(path, password, &secret_key, kdf, DEFAULT_VAULT_NAME)?;
    Ok((vault, secret_key))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::TEST_KDF;
    use crate::keystore::MemoryKeyStore;

    const PASSWORD: &str = "correct horse battery staple";

    #[test]
    fn creates_the_directory_and_saves_a_new_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");
        let store = MemoryKeyStore::default();

        let (vault, key) = create_account(&path, PASSWORD, &store, TEST_KDF).unwrap();

        assert_eq!(store.load().unwrap().unwrap().expose(), key.expose());
        assert_eq!(vault.vaults().unwrap()[0].1, DEFAULT_VAULT_NAME);
        LockedVault::open(&path)
            .unwrap()
            .unlock(PASSWORD, &key, &TEST_KDF)
            .unwrap();
    }

    #[test]
    fn reuses_a_stored_key() {
        let dir = tempfile::tempdir().unwrap();
        let store = MemoryKeyStore::default();
        let stored = SecretKey::generate().unwrap();
        store.save(&stored).unwrap();

        let (_, key) =
            create_account(&dir.path().join("vault.db"), PASSWORD, &store, TEST_KDF).unwrap();

        assert_eq!(key.expose(), stored.expose());
    }

    #[test]
    fn refuses_weak_passwords_and_existing_files_without_touching_the_key_store() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let store = MemoryKeyStore::default();

        assert!(matches!(
            create_account(&path, "short", &store, TEST_KDF),
            Err(Error::WeakPassword)
        ));
        std::fs::write(&path, b"").unwrap();
        assert!(matches!(
            create_account(&path, PASSWORD, &store, TEST_KDF),
            Err(Error::AlreadyExists)
        ));
        assert!(store.load().unwrap().is_none());
    }
}
