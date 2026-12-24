use std::sync::Mutex;

use crate::error::{Error, Result};
use crate::secret_key::SecretKey;

/// What is stored, found out without prompting anyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    Missing,
    /// Not readable by this Windows account.
    Unreadable,
    Stored,
    /// Behind Windows Hello. `available` is false once the Hello key is gone.
    Hello {
        available: bool,
    },
}

pub trait SecretKeyStore {
    fn state(&self) -> Result<KeyState> {
        match self.load() {
            Ok(None) => Ok(KeyState::Missing),
            Ok(Some(_)) => Ok(KeyState::Stored),
            Err(Error::UnreadableSecretKey) => Ok(KeyState::Unreadable),
            Err(e) => Err(e),
        }
    }
    /// Prompts for Windows Hello if the key is behind it.
    fn load(&self) -> Result<Option<SecretKey>>;
    /// Fails if a key is already stored: overwriting it would lock the user out of their vault.
    fn save(&self, key: &SecretKey) -> Result<()>;
    /// Moves a stored key that is unreadable or behind Windows Hello out of the way, without
    /// deleting it, so `save` can store a new one. Fails on a plain readable key.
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
pub use dpapi::{DpapiKeyStore, HelloChange};

#[cfg(windows)]
mod dpapi {
    use std::fs;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use windows::Win32::Foundation::{HLOCAL, LocalFree};
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    };
    use windows::core::PCWSTR;
    use zeroize::Zeroizing;

    use super::{KeyState, SecretKeyStore};
    use crate::error::{Error, Result};
    use crate::hello::{self, Signer, WindowsHello};
    use crate::secret_key::SecretKey;

    // Domain separation: another program calling CryptUnprotectData on this file must also pass this value.
    const ENTROPY: &[u8] = b"sarout/secret-key/v1";

    /// Stores the Secret Key in a file protected with DPAPI for the current Windows user.
    #[derive(Clone)]
    pub struct DpapiKeyStore {
        path: PathBuf,
        signer: Arc<dyn Signer>,
    }

    impl DpapiKeyStore {
        pub fn new(path: impl Into<PathBuf>) -> Self {
            Self {
                path: path.into(),
                signer: Arc::new(WindowsHello),
            }
        }

        #[cfg(test)]
        pub(super) fn with_signer(path: impl Into<PathBuf>, signer: Arc<dyn Signer>) -> Self {
            Self {
                path: path.into(),
                signer,
            }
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

    impl DpapiKeyStore {
        /// Whether Windows Hello is set up on this PC.
        pub fn hello_supported() -> bool {
            hello::is_supported()
        }

        /// Gets ready to put the stored key behind Windows Hello, or take it back out: this is the
        /// part that prompts. `None` if it is already that way. `key` is what `load` returned, so
        /// the caller has proven the master password with it and Hello isn't asked twice.
        pub fn prepare_hello(&self, key: &SecretKey, on: bool) -> Result<Option<HelloChange>> {
            let content = self.content()?.ok_or(Error::MissingSecretKey)?;
            let old = hello::is_locked(&content)
                .then(|| hello::credential_name(&content))
                .transpose()?;
            if on == old.is_some() {
                return Ok(None);
            }
            let mut change = HelloChange {
                store: self.clone(),
                content: Zeroizing::new(Vec::new()),
                created: None,
                remove: old,
            };
            if on {
                change.content = Zeroizing::new(hello::lock(self.signer.as_ref(), key)?);
                change.created = Some(hello::credential_name(&change.content)?);
            } else {
                change.content = Zeroizing::new(key.expose().to_vec());
            }
            Ok(Some(change))
        }

        /// The file without its DPAPI layer.
        fn content(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
            let protected = match fs::read(&self.path) {
                Ok(bytes) => bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(io_error(e)),
            };
            // A file copied from another account or PC fails here. A read error above does not: it
            // can be transient, and must not get the file moved aside.
            unprotect(&protected).map(Some)
        }

        fn write(&self, content: &[u8], replace: bool) -> Result<()> {
            let protected = protect(content)?;
            let dir = match self.path.parent() {
                Some(dir) if !dir.as_os_str().is_empty() => dir,
                _ => Path::new("."),
            };
            fs::create_dir_all(dir).map_err(io_error)?;

            // Written to a temp file and moved into place only once complete: a crash mid-write must
            // not leave a truncated key that can neither be loaded nor replaced.
            let mut tmp = tempfile::Builder::new()
                .prefix(".secret-key-")
                .tempfile_in(dir)
                .map_err(io_error)?;
            tmp.write_all(&protected).map_err(io_error)?;
            tmp.as_file().sync_all().map_err(io_error)?;
            let tmp = tmp.into_temp_path();
            let persisted = if replace {
                tmp.persist(&self.path)
            } else {
                tmp.persist_noclobber(&self.path)
            };
            persisted.map_err(|e| match e.error.kind() {
                std::io::ErrorKind::AlreadyExists => already_stored(),
                _ => io_error(e.error),
            })
        }
    }

    impl SecretKeyStore for DpapiKeyStore {
        fn state(&self) -> Result<KeyState> {
            match self.content() {
                Ok(None) => Ok(KeyState::Missing),
                Ok(Some(content)) if hello::is_locked(&content) => {
                    let name = hello::credential_name(&content)?;
                    // A Hello service that can't answer is not a lost key.
                    let available = self.signer.exists(&name).unwrap_or(true);
                    Ok(KeyState::Hello { available })
                }
                Ok(Some(content)) if content.len() == SecretKey::LEN => Ok(KeyState::Stored),
                Ok(Some(_)) | Err(Error::UnreadableSecretKey) => Ok(KeyState::Unreadable),
                Err(e) => Err(e),
            }
        }

        fn load(&self) -> Result<Option<SecretKey>> {
            let Some(plain) = self.content()? else {
                return Ok(None);
            };
            if hello::is_locked(&plain) {
                return hello::unlock(self.signer.as_ref(), &plain).map(Some);
            }
            let bytes: [u8; SecretKey::LEN] = plain
                .as_slice()
                .try_into()
                .map_err(|_| Error::UnreadableSecretKey)?;
            Ok(Some(SecretKey::from_bytes(bytes)))
        }

        fn set_aside_unreadable(&self) -> Result<()> {
            if !matches!(self.state()?, KeyState::Unreadable | KeyState::Hello { .. }) {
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
            self.write(key.expose(), false)
        }
    }

    /// A prepared change to how the key is stored. Dropped without `commit`, or if the write
    /// fails, it deletes the credential it created.
    pub struct HelloChange {
        store: DpapiKeyStore,
        content: Zeroizing<Vec<u8>>,
        created: Option<String>,
        remove: Option<String>,
    }

    impl HelloChange {
        /// Writes the file. Never prompts.
        pub fn commit(mut self) -> Result<()> {
            self.store.write(&self.content, true)?;
            self.created = None;
            // Best effort: a leftover credential opens nothing.
            if let Some(name) = &self.remove {
                let _ = self.store.signer.delete(name);
            }
            Ok(())
        }
    }

    impl Drop for HelloChange {
        fn drop(&mut self) {
            if let Some(name) = &self.created {
                let _ = self.store.signer.delete(name);
            }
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

    #[cfg(windows)]
    #[derive(Default)]
    struct FakeHello {
        keys: Mutex<std::collections::HashSet<String>>,
        cancel: std::sync::atomic::AtomicBool,
    }

    #[cfg(windows)]
    impl crate::hello::Signer for FakeHello {
        fn create(&self, name: &str) -> Result<()> {
            self.keys.lock().unwrap().insert(name.into());
            Ok(())
        }
        fn sign(&self, name: &str, challenge: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>> {
            if self.cancel.load(std::sync::atomic::Ordering::SeqCst) {
                return Err(Error::HelloCancelled);
            }
            if !self.exists(name)? {
                return Err(Error::HelloUnavailable);
            }
            Ok(zeroize::Zeroizing::new(
                [name.as_bytes(), challenge].concat(),
            ))
        }
        fn exists(&self, name: &str) -> Result<bool> {
            Ok(self.keys.lock().unwrap().contains(name))
        }
        fn delete(&self, name: &str) -> Result<()> {
            self.keys.lock().unwrap().remove(name);
            Ok(())
        }
    }

    #[cfg(windows)]
    fn set_hello(store: &DpapiKeyStore, key: &SecretKey, on: bool) -> Result<()> {
        match store.prepare_hello(key, on)? {
            Some(change) => change.commit(),
            None => Ok(()),
        }
    }

    #[cfg(windows)]
    #[test]
    fn hello_locks_the_stored_key_and_can_be_taken_off() {
        use std::sync::Arc;
        use std::sync::atomic::Ordering;

        let dir = tempfile::tempdir().unwrap();
        let hello = Arc::new(FakeHello::default());
        let store = DpapiKeyStore::with_signer(dir.path().join("secret.key"), hello.clone());
        let key = SecretKey::generate().unwrap();
        store.save(&key).unwrap();

        hello.cancel.store(true, Ordering::SeqCst);
        assert!(matches!(
            set_hello(&store, &key, true),
            Err(Error::HelloCancelled)
        ));
        assert_eq!(store.state().unwrap(), KeyState::Stored);
        assert!(
            hello.keys.lock().unwrap().is_empty(),
            "credential left over"
        );

        hello.cancel.store(false, Ordering::SeqCst);
        drop(store.prepare_hello(&key, true).unwrap());
        assert_eq!(store.state().unwrap(), KeyState::Stored);
        assert!(
            hello.keys.lock().unwrap().is_empty(),
            "credential left over"
        );

        set_hello(&store, &key, true).unwrap();
        assert_eq!(store.state().unwrap(), KeyState::Hello { available: true });
        assert_eq!(store.load().unwrap().unwrap().expose(), key.expose());

        hello.cancel.store(true, Ordering::SeqCst);
        assert!(matches!(store.load(), Err(Error::HelloCancelled)));

        hello.cancel.store(false, Ordering::SeqCst);
        set_hello(&store, &key, false).unwrap();
        assert_eq!(store.state().unwrap(), KeyState::Stored);
        assert!(hello.keys.lock().unwrap().is_empty());

        // The Hello key disappears: only setting the file aside gets a new key in.
        set_hello(&store, &key, true).unwrap();
        hello.keys.lock().unwrap().clear();
        assert_eq!(store.state().unwrap(), KeyState::Hello { available: false });
        assert!(matches!(store.load(), Err(Error::HelloUnavailable)));
        store.set_aside_unreadable().unwrap();
        store.save(&key).unwrap();
        assert_eq!(store.state().unwrap(), KeyState::Stored);
    }
}
