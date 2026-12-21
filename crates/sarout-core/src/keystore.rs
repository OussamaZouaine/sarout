use std::sync::Mutex;

use crate::error::{Error, Result};
use crate::secret_key::SecretKey;

pub trait SecretKeyStore {
    fn load(&self) -> Result<Option<SecretKey>>;
    /// Fails if a key is already stored: overwriting it would lock the user out of their vault.
    fn save(&self, key: &SecretKey) -> Result<()>;
    /// Moves a stored key that `load` reports as unreadable out of the way, without deleting it, so
    /// `save` can store a new one. Fails on a readable key.
    fn set_aside_unreadable(&self) -> Result<()> {
        Err(Error::KeyStore("there is no unreadable key to move".into()))
    }
}

#[derive(Debug, Default)]
pub struct MemoryKeyStore(Mutex<Option<SecretKey>>);

impl SecretKeyStore for MemoryKeyStore {
    fn load(&self) -> Result<Option<SecretKey>> {
        Ok(self.lock()?.as_ref().map(SecretKey::duplicate))
    }

    fn save(&self, key: &SecretKey) -> Result<()> {
        let mut slot = self.lock()?;
        if slot.is_some() {
            return Err(Error::KeyStore("a Secret Key is already stored".into()));
        }
        *slot = Some(key.duplicate());
        Ok(())
    }
}

impl MemoryKeyStore {
    fn lock(&self) -> Result<std::sync::MutexGuard<'_, Option<SecretKey>>> {
        self.0
            .lock()
            .map_err(|_| Error::KeyStore("key store lock poisoned".into()))
    }
}

#[cfg(windows)]
pub use dpapi::DpapiKeyStore;

#[cfg(windows)]
mod dpapi {
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};

    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;
    use zeroize::Zeroizing;

    use super::SecretKeyStore;
    use crate::error::{Error, Result};
    use crate::secret_key::SecretKey;

    // Domain separation: another program calling CryptUnprotectData on this file must also pass this value.
    const ENTROPY: &[u8] = b"sarout/secret-key/v1";

    /// Stores the Secret Key in a file protected with DPAPI for the current Windows user.
    #[derive(Debug, Clone)]
    pub struct DpapiKeyStore {
        path: PathBuf,
    }

    impl DpapiKeyStore {
        pub fn new(path: impl Into<PathBuf>) -> Self {
            Self { path: path.into() }
        }

        /// `%APPDATA%\Sarout\secret.key`
        pub fn default_location() -> Result<Self> {
            let appdata = std::env::var_os("APPDATA")
                .ok_or_else(|| Error::KeyStore("APPDATA is not set".into()))?;
            Ok(Self::new(
                Path::new(&appdata).join("Sarout").join("secret.key"),
            ))
        }

        pub fn path(&self) -> &Path {
            &self.path
        }
    }

    impl SecretKeyStore for DpapiKeyStore {
        fn load(&self) -> Result<Option<SecretKey>> {
            let protected = match fs::read(&self.path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(io_error(e)),
            };
            // A file copied from another account or PC fails here. A read error above does not: it
            // can be transient, and must not get the file moved aside.
            let plain = unprotect(&protected)?;
            let bytes: [u8; SecretKey::LEN] = plain
                .as_slice()
                .try_into()
                .map_err(|_| Error::UnreadableSecretKey)?;
            Ok(Some(SecretKey::from_bytes(bytes)))
        }

        fn set_aside_unreadable(&self) -> Result<()> {
            if !matches!(self.load(), Err(Error::UnreadableSecretKey)) {
                return Err(Error::KeyStore("there is no unreadable key to move".into()));
            }
            // rename overwrites on Windows, so take the first free name.
            let target = (0u32..)
                .map(|n| match n {
                    0 => self.path.with_extension("key.old"),
                    n => self.path.with_extension(format!("key.old{n}")),
                })
                .find(|p| !p.exists())
                .ok_or_else(|| Error::KeyStore("no free name for the old key file".into()))?;
            fs::rename(&self.path, target).map_err(io_error)
        }

        fn save(&self, key: &SecretKey) -> Result<()> {
            if self.path.exists() {
                return Err(already_stored());
            }
            let protected = protect(key.expose())?;
            let dir = match self.path.parent() {
                Some(dir) if !dir.as_os_str().is_empty() => dir,
                _ => Path::new("."),
            };
            fs::create_dir_all(dir).map_err(io_error)?;

            // Written to a temp file and moved into place only once complete: a crash mid-write must not
            // leave a truncated key that can neither be loaded nor replaced.
            let mut tmp = tempfile::Builder::new()
                .prefix(".secret-key-")
                .tempfile_in(dir)
                .map_err(io_error)?;
            tmp.write_all(&protected).map_err(io_error)?;
            tmp.as_file().sync_all().map_err(io_error)?;
            tmp.into_temp_path()
                .persist_noclobber(&self.path)
                .map_err(|e| match e.error.kind() {
                    std::io::ErrorKind::AlreadyExists => already_stored(),
                    _ => io_error(e.error),
                })
        }
    }

    fn already_stored() -> Error {
        Error::KeyStore("a Secret Key is already stored".into())
    }

    fn io_error(e: std::io::Error) -> Error {
        Error::KeyStore(e.to_string())
    }

    fn blob(data: &[u8]) -> CRYPT_INTEGER_BLOB {
        CRYPT_INTEGER_BLOB {
            cbData: data.len() as u32,
            pbData: data.as_ptr().cast_mut(),
        }
    }

    #[allow(unsafe_code)]
    fn protect(data: &[u8]) -> Result<Vec<u8>> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: input and entropy point to live slices for the duration of the call (DPAPI only reads them);
        // on success, output is a LocalAlloc buffer we copy out of and then free exactly once.
        unsafe {
            CryptProtectData(
                &input,
                PCWSTR::null(),
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
            .map_err(|e| Error::KeyStore(format!("DPAPI protect failed: {e}")))?;
            let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
            LocalFree(Some(HLOCAL(output.pbData.cast())));
            Ok(out)
        }
    }

    #[allow(unsafe_code)]
    fn unprotect(data: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        let input = blob(data);
        let entropy = blob(ENTROPY);
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: as in `protect`. The plaintext buffer is wiped before it is freed.
        unsafe {
            CryptUnprotectData(
                &input,
                None,
                Some(&entropy),
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut output,
            )
            .map_err(|_| Error::UnreadableSecretKey)?;
            let plain = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let out = Zeroizing::new(plain.to_vec());
            zeroize::Zeroize::zeroize(plain);
            LocalFree(Some(HLOCAL(output.pbData.cast())));
            Ok(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exercise(store: &dyn SecretKeyStore) {
        assert!(store.load().unwrap().is_none());
        let key = SecretKey::generate().unwrap();
        store.save(&key).unwrap();
        assert_eq!(store.load().unwrap().unwrap().expose(), key.expose());
        let other = SecretKey::generate().unwrap();
        assert!(
            store.save(&other).is_err(),
            "an existing key was overwritten"
        );
        assert_eq!(store.load().unwrap().unwrap().expose(), key.expose());
    }

    #[test]
    fn memory_store_round_trips_and_never_overwrites() {
        exercise(&MemoryKeyStore::default());
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_store_round_trips_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let store = DpapiKeyStore::new(dir.path().join("nested").join("secret.key"));
        exercise(&store);
        let leftovers = std::fs::read_dir(store.path().parent().unwrap())
            .unwrap()
            .count();
        assert_eq!(leftovers, 1, "temp files left next to secret.key");
        let on_disk = std::fs::read(store.path()).unwrap();
        let key = store.load().unwrap().unwrap();
        assert!(
            !on_disk.windows(SecretKey::LEN).any(|w| w == key.expose()),
            "the Secret Key is stored in plaintext"
        );
    }

    #[cfg(windows)]
    #[test]
    fn dpapi_store_moves_only_an_unreadable_key_aside() {
        let dir = tempfile::tempdir().unwrap();
        let store = DpapiKeyStore::new(dir.path().join("secret.key"));
        assert!(store.set_aside_unreadable().is_err());

        for (content, old) in [(b"first", "secret.key.old"), (b"other", "secret.key.old1")] {
            std::fs::write(store.path(), content).unwrap();
            assert!(matches!(store.load(), Err(Error::UnreadableSecretKey)));
            store.set_aside_unreadable().unwrap();
            assert!(store.load().unwrap().is_none());
            assert_eq!(std::fs::read(dir.path().join(old)).unwrap(), content);
        }
        assert_eq!(
            std::fs::read(dir.path().join("secret.key.old")).unwrap(),
            b"first"
        );

        store.save(&SecretKey::generate().unwrap()).unwrap();
        assert!(store.set_aside_unreadable().is_err());
        assert!(store.load().unwrap().is_some());
    }
}
