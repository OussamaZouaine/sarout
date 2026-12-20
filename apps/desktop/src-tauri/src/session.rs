use std::io;
use std::path::{Path, PathBuf};

use sarout_core::{
    Error, KdfParams, SecretKeyStore, UnlockedVault, check_master_password, create_account,
};
use zeroize::Zeroizing;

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
    let (vault, secret_key) = create_account(path, password, key_store, kdf)?;
    Ok((vault, secret_key.to_kit_string()))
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
    fn a_refused_password_leaves_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");

        let err = create(&path, "short", &MemoryKeyStore::default(), FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::WeakPassword));
        assert!(!kit_pending_marker(&path).exists());
        assert!(!path.exists());
    }
}
