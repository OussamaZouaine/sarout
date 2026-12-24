//! The Windows Hello lock on the stored Secret Key (docs/CRYPTO.md, "Windows Hello").

use hkdf::Hkdf;
use secrecy::ExposeSecretMut;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::crypto::{self, Key, NONCE_LEN};
use crate::error::{Error, Result};
use crate::secret_key::SecretKey;

const MAGIC: &[u8; 8] = b"SRHELLO1";
const LABEL: &[u8] = b"sarout/hello/v1";
const CHALLENGE_LEN: usize = 32;

/// The Hello key holder. A trait so tests run without prompts.
pub(crate) trait Signer: Send + Sync {
    fn create(&self, name: &str) -> Result<()>;
    /// Prompts the user.
    fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>>;
    /// Never prompts.
    fn exists(&self, name: &str) -> Result<bool>;
    fn delete(&self, name: &str) -> Result<()>;
}

pub(crate) fn is_locked(content: &[u8]) -> bool {
    content.starts_with(MAGIC)
}

/// The credential a locked file needs.
pub(crate) fn credential_name(content: &[u8]) -> Result<String> {
    let id = content
        .strip_prefix(MAGIC)
        .and_then(|rest| rest.get(..8))
        .ok_or(Error::UnreadableSecretKey)?;
    Ok(id
        .iter()
        .fold("sarout-".to_owned(), |name, b| name + &format!("{b:02x}")))
}

/// Creates a Hello credential and returns `secret_key` locked with it.
pub(crate) fn lock(signer: &dyn Signer, secret_key: &SecretKey) -> Result<Vec<u8>> {
    let challenge = crypto::random_array::<CHALLENGE_LEN>()?;
    let mut content = MAGIC.to_vec();
    content.extend_from_slice(&challenge);
    let name = credential_name(&content)?;
    signer.create(&name)?;
    let sealed = signer
        .sign(&name, &challenge)
        .and_then(|signature| derive(&signature, &challenge))
        .and_then(|key| crypto::seal(&key, LABEL, secret_key.expose()));
    match sealed {
        Ok(sealed) => {
            content.extend_from_slice(&sealed.nonce);
            content.extend_from_slice(&sealed.ciphertext);
            Ok(content)
        }
        Err(e) => {
            // Best effort: nothing refers to this credential.
            let _ = signer.delete(&name);
            Err(e)
        }
    }
}

pub(crate) fn unlock(signer: &dyn Signer, content: &[u8]) -> Result<SecretKey> {
    let name = credential_name(content)?;
    let (challenge, rest) = content[MAGIC.len()..]
        .split_at_checked(CHALLENGE_LEN)
        .ok_or(Error::UnreadableSecretKey)?;
    let (nonce, ciphertext) = rest
        .split_at_checked(NONCE_LEN)
        .ok_or(Error::UnreadableSecretKey)?;
    let key = derive(&signer.sign(&name, challenge)?, challenge)?;
    let plain =
        crypto::open(&key, nonce, LABEL, ciphertext).map_err(|_| Error::HelloUnavailable)?;
    let bytes: [u8; SecretKey::LEN] = plain
        .as_slice()
        .try_into()
        .map_err(|_| Error::UnreadableSecretKey)?;
    Ok(SecretKey::from_bytes(bytes))
}

fn derive(signature: &[u8], challenge: &[u8]) -> Result<Key> {
    let mut key = Key::default();
    Hkdf::<Sha256>::new(Some(challenge), signature)
        .expand(LABEL, key.expose_secret_mut())
        .map_err(|_| Error::Kdf)?;
    Ok(key)
}

#[cfg(windows)]
pub(crate) use windows_hello::{WindowsHello, is_supported};

#[cfg(windows)]
mod windows_hello {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    use windows::Security::Credentials::{
        KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
    };
    use windows::Security::Cryptography::CryptographicBuffer;
    use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
    use windows::core::{Array, HSTRING, w};
    use zeroize::Zeroizing;

    use super::Signer;
    use crate::error::{Error, Result};

    pub(crate) fn is_supported() -> bool {
        KeyCredentialManager::IsSupportedAsync()
            .and_then(|op| op.join())
            .unwrap_or(false)
    }

    pub(crate) struct WindowsHello;

    impl Signer for WindowsHello {
        fn create(&self, name: &str) -> Result<()> {
            let _front = BringPromptToFront::start();
            let created = KeyCredentialManager::RequestCreateAsync(
                &HSTRING::from(name),
                KeyCredentialCreationOption::ReplaceExisting,
            )
            .and_then(|op| op.join())
            .map_err(failed)?;
            check(created.Status().map_err(failed)?)
        }

        fn sign(&self, name: &str, challenge: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
            let credential = open(name)?.ok_or(Error::HelloUnavailable)?;
            let _front = BringPromptToFront::start();
            let buffer = CryptographicBuffer::CreateFromByteArray(challenge).map_err(failed)?;
            let signed = credential
                .RequestSignAsync(&buffer)
                .and_then(|op| op.join())
                .map_err(failed)?;
            check(signed.Status().map_err(failed)?)?;
            let mut bytes = Array::<u8>::new();
            signed
                .Result()
                .and_then(|result| CryptographicBuffer::CopyToByteArray(&result, &mut bytes))
                .map_err(failed)?;
            let signature = Zeroizing::new(bytes.to_vec());
            zeroize::Zeroize::zeroize(&mut *bytes);
            Ok(signature)
        }

        fn exists(&self, name: &str) -> Result<bool> {
            Ok(open(name)?.is_some())
        }

        fn delete(&self, name: &str) -> Result<()> {
            KeyCredentialManager::DeleteAsync(&HSTRING::from(name))
                .and_then(|op| op.join())
                .map_err(failed)
        }
    }

    fn open(name: &str) -> Result<Option<KeyCredential>> {
        let opened = KeyCredentialManager::OpenAsync(&HSTRING::from(name))
            .and_then(|op| op.join())
            .map_err(failed)?;
        let status = opened.Status().map_err(failed)?;
        if status == KeyCredentialStatus::NotFound {
            return Ok(None);
        }
        check(status)?;
        opened.Credential().map(Some).map_err(failed)
    }

    fn check(status: KeyCredentialStatus) -> Result<()> {
        match status {
            KeyCredentialStatus::Success => Ok(()),
            KeyCredentialStatus::UserCanceled | KeyCredentialStatus::UserPrefersPassword => {
                Err(Error::HelloCancelled)
            }
            KeyCredentialStatus::NotFound => Err(Error::HelloUnavailable),
            _ => Err(Error::HelloFailed),
        }
    }

    fn failed(_: windows::core::Error) -> Error {
        Error::HelloFailed
    }

    /// Windows often opens the Hello prompt behind the app that asked for it, so this looks for it
    /// while a request is running and brings it forward once.
    struct BringPromptToFront(Arc<AtomicBool>);

    impl BringPromptToFront {
        fn start() -> Self {
            let done = Arc::new(AtomicBool::new(false));
            let stop = Arc::clone(&done);
            std::thread::spawn(move || {
                for _ in 0..50 {
                    std::thread::sleep(Duration::from_millis(100));
                    if stop.load(Ordering::SeqCst) || focus_prompt() {
                        return;
                    }
                }
            });
            Self(done)
        }
    }

    impl Drop for BringPromptToFront {
        fn drop(&mut self) {
            self.0.store(true, Ordering::SeqCst);
        }
    }

    #[allow(unsafe_code)]
    fn focus_prompt() -> bool {
        // SAFETY: both calls take only a constant class name and the handle just returned.
        unsafe {
            FindWindowW(w!("Credential Dialog Xaml Host"), None)
                .is_ok_and(|window| SetForegroundWindow(window).as_bool())
        }
    }
}
