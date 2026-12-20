use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use sarout_core::{
    Error, KdfParams, LockedVault, SecretKeyStore, UnlockedVault, check_master_password,
    create_account,
};
use zeroize::Zeroizing;

/// The unlocked vault, if any. Replacing it with `None` drops the vault, which zeroizes its keys.
#[derive(Default)]
pub struct Session(Mutex<Option<UnlockedVault>>);

impl Session {
    pub fn set(&self, vault: Option<UnlockedVault>) {
        // A panic while the lock was held must not keep the vault unlocked: take the lock over.
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = vault;
    }

    pub fn is_unlocked(&self) -> bool {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some()
    }
}

// While this file exists the user hasn't confirmed saving the emergency kit (a crash or a closed
// window during onboarding); unlocking shows the kit again until they do.
fn kit_pending_marker(vault: &Path) -> PathBuf {
    vault.with_file_name("kit-pending")
}

/// Creates the vault and returns it with the emergency kit string.
pub fn create(
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(UnlockedVault, Zeroizing<String>), Error> {
    // Checked before the marker is written, so a refused password leaves nothing behind.
    check_master_password(password)?;
    // The marker goes before the vault so no crash can leave a vault without it; the exists check
    // keeps an existing, already confirmed vault from getting one.
    if path.exists() {
        return Err(Error::AlreadyExists);
    }
    let marker = kit_pending_marker(path);
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&marker, b"")?;
    match create_account(path, password, key_store, kdf) {
        Ok((vault, secret_key)) => Ok((vault, secret_key.to_kit_string())),
        Err(e) => {
            // No vault came of it, so no kit is pending; a stray marker would show a kit at the
            // first unlock of a vault made later (say by `sarout init`) whose kit was confirmed.
            let _ = std::fs::remove_file(&marker);
            Err(e)
        }
    }
}

/// Unlocks the vault. Returns the emergency kit string too while the kit is still unconfirmed.
pub fn unlock(
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(UnlockedVault, Option<Zeroizing<String>>), Error> {
    let locked = LockedVault::open(path)?;
    let secret_key = key_store.load()?.ok_or(Error::MissingSecretKey)?;
    let vault = locked.unlock(password, &secret_key, &kdf)?;
    // Only after a successful unlock: the kit must never be shown to someone who can't open the vault.
    let kit = kit_pending_marker(path)
        .exists()
        .then(|| secret_key.to_kit_string());
    Ok((vault, kit))
}

pub fn confirm_kit_saved(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(kit_pending_marker(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use sarout_core::MemoryKeyStore;

    use super::*;

    // Real Argon2 parameters take minutes in a debug build.
    const FAST_KDF: KdfParams = KdfParams {
        mem_kib: 8,
        iterations: 1,
        parallelism: 1,
    };
    const PASSWORD: &str = "correct horse battery";

    #[test]
    fn create_leaves_the_marker_until_the_kit_is_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");

        create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        assert!(kit_pending_marker(&path).exists());

        confirm_kit_saved(&path).unwrap();
        assert!(!kit_pending_marker(&path).exists());
        confirm_kit_saved(&path).unwrap();
    }

    #[test]
    fn unlock_returns_the_kit_only_while_it_is_unconfirmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let (_, kit) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();

        let (_, shown) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert_eq!(shown.as_deref(), Some(&*kit));

        confirm_kit_saved(&path).unwrap();
        let (_, shown) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(shown.is_none());
    }

    #[test]
    fn a_wrong_password_unlocks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        create(&path, PASSWORD, &keys, FAST_KDF).unwrap();

        let err = unlock(&path, "wrong horse battery", &keys, FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::WrongCredentials));
    }

    struct BrokenKeyStore;

    impl SecretKeyStore for BrokenKeyStore {
        fn load(&self) -> Result<Option<sarout_core::SecretKey>, Error> {
            Ok(None)
        }
        fn save(&self, _: &sarout_core::SecretKey) -> Result<(), Error> {
            Err(Error::KeyStore("broken".into()))
        }
    }

    #[test]
    fn a_failed_create_leaves_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");

        let err = create(&path, PASSWORD, &BrokenKeyStore, FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::KeyStore(_)));
        assert!(!kit_pending_marker(&path).exists());
        assert!(!path.exists());
    }

    #[test]
    fn a_refused_password_leaves_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");

        let err = create(&path, "short", &MemoryKeyStore::default(), FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::WeakPassword));
        assert!(!kit_pending_marker(&path).exists());
        assert!(!path.exists());
    }
}
