//! Suite 1 building blocks, as specified in docs/CRYPTO.md.

use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use hkdf::Hkdf;
use secrecy::{ExposeSecret, ExposeSecretMut, SecretBox};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::error::{Error, Result};
use crate::secret_key::SecretKey;

pub const SUITE_1: u16 = 1;
pub const KEY_LEN: usize = 32;
pub const NONCE_LEN: usize = 24;
pub const SALT_LEN: usize = 16;

pub(crate) type Key = SecretBox<[u8; KEY_LEN]>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub mem_kib: u32,
    pub iterations: u32,
    pub parallelism: u32,
}

impl KdfParams {
    pub const DEFAULT: Self = Self {
        mem_kib: 262_144,
        iterations: 8,
        parallelism: 4,
    };

    // Upper bounds for values read from a vault file: a tampered `meta` row must fail, not exhaust memory.
    const MAX_MEM_KIB: u32 = 4 * 1024 * 1024;
    const MAX_ITERATIONS: u32 = 64;
    const MAX_PARALLELISM: u32 = 16;

    pub(crate) fn is_below(&self, target: &Self) -> bool {
        self.mem_kib < target.mem_kib || self.iterations < target.iterations
    }

    pub(crate) fn max(&self, other: &Self) -> Self {
        Self {
            mem_kib: self.mem_kib.max(other.mem_kib),
            iterations: self.iterations.max(other.iterations),
            parallelism: self.parallelism.max(other.parallelism),
        }
    }

    fn to_argon2(self) -> Result<Params> {
        if self.mem_kib > Self::MAX_MEM_KIB
            || self.iterations > Self::MAX_ITERATIONS
            || self.parallelism > Self::MAX_PARALLELISM
        {
            return Err(Error::UnsupportedFormat);
        }
        Params::new(
            self.mem_kib,
            self.iterations,
            self.parallelism,
            Some(KEY_LEN),
        )
        .map_err(|_| Error::UnsupportedFormat)
    }
}

pub(crate) fn random_array<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0u8; N];
    getrandom::fill(&mut out)?;
    Ok(out)
}

pub(crate) fn random_key() -> Result<Key> {
    let mut key = Key::default();
    getrandom::fill(key.expose_secret_mut())?;
    Ok(key)
}

pub(crate) fn derive_kek(
    password: &str,
    secret_key: &SecretKey,
    salt: &[u8],
    params: &KdfParams,
) -> Result<Key> {
    let normalized: Zeroizing<String> = Zeroizing::new(password.nfkc().collect());
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.to_argon2()?);
    let mut pw_key = Zeroizing::new([0u8; KEY_LEN]);
    argon
        .hash_password_into(normalized.as_bytes(), salt, pw_key.as_mut())
        .map_err(|_| Error::Kdf)?;

    let mut ikm = Zeroizing::new([0u8; KEY_LEN + SecretKey::LEN]);
    ikm[..KEY_LEN].copy_from_slice(pw_key.as_ref());
    ikm[KEY_LEN..].copy_from_slice(secret_key.expose());

    let mut kek = Key::default();
    Hkdf::<Sha256>::new(Some(salt), ikm.as_ref())
        .expand(b"sarout/kek/v1", kek.expose_secret_mut())
        .map_err(|_| Error::Kdf)?;
    Ok(kek)
}

pub(crate) struct Sealed {
    pub nonce: [u8; NONCE_LEN],
    pub ciphertext: Vec<u8>,
}

pub(crate) fn seal(key: &Key, aad: &[u8], plaintext: &[u8]) -> Result<Sealed> {
    let nonce = random_array::<NONCE_LEN>()?;
    let cipher =
        XChaCha20Poly1305::new_from_slice(key.expose_secret()).map_err(|_| Error::Encrypt)?;
    let ciphertext = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| Error::Encrypt)?;
    Ok(Sealed { nonce, ciphertext })
}

/// Authentication failed: wrong key, wrong AAD, or tampered nonce or ciphertext.
#[derive(Debug)]
pub(crate) struct OpenFailed;

pub(crate) fn open(
    key: &Key,
    nonce: &[u8],
    aad: &[u8],
    ciphertext: &[u8],
) -> Result<Zeroizing<Vec<u8>>, OpenFailed> {
    let nonce = XNonce::try_from(nonce).map_err(|_| OpenFailed)?;
    let cipher = XChaCha20Poly1305::new_from_slice(key.expose_secret()).map_err(|_| OpenFailed)?;
    cipher
        .decrypt(
            &nonce,
            Payload {
                msg: ciphertext,
                aad,
            },
        )
        .map(Zeroizing::new)
        .map_err(|_| OpenFailed)
}

pub(crate) fn key_from_plaintext(bytes: &[u8]) -> Result<Key, OpenFailed> {
    let array: &[u8; KEY_LEN] = bytes.try_into().map_err(|_| OpenFailed)?;
    let mut key = Key::default();
    key.expose_secret_mut().copy_from_slice(array);
    Ok(key)
}

// AAD layouts (docs/CRYPTO.md, "Byte encoding"): fixed-width fields after a constant label.

pub(crate) fn aad_vault_key(suite: u16, vault_id: &Uuid) -> Vec<u8> {
    aad(b"sarout/vault-key/v1", suite, &[vault_id], None)
}

pub(crate) fn aad_vault_name(suite: u16, vault_id: &Uuid) -> Vec<u8> {
    aad(b"sarout/vault-name/v1", suite, &[vault_id], None)
}

pub(crate) fn aad_item(suite: u16, vault_id: &Uuid, item_id: &Uuid, revision: u64) -> Vec<u8> {
    aad(
        b"sarout/item/v1",
        suite,
        &[vault_id, item_id],
        Some(revision),
    )
}

fn aad(label: &[u8], suite: u16, ids: &[&Uuid], revision: Option<u64>) -> Vec<u8> {
    let mut out = Vec::with_capacity(label.len() + 2 + 16 * ids.len() + 8);
    out.extend_from_slice(label);
    out.extend_from_slice(&suite.to_le_bytes());
    for id in ids {
        out.extend_from_slice(id.as_bytes());
    }
    if let Some(revision) = revision {
        out.extend_from_slice(&revision.to_le_bytes());
    }
    out
}

// Tests run hundreds of derivations; real parameters would take minutes in debug builds.
#[cfg(test)]
pub(crate) const TEST_KDF: KdfParams = KdfParams {
    mem_kib: 8,
    iterations: 1,
    parallelism: 1,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const FAST: KdfParams = TEST_KDF;

    fn key() -> Key {
        random_key().unwrap()
    }

    #[test]
    fn seal_open_round_trip() {
        let k = key();
        let sealed = seal(&k, b"aad", b"hello").unwrap();
        let plain = open(&k, &sealed.nonce, b"aad", &sealed.ciphertext).unwrap();
        assert_eq!(plain.as_slice(), b"hello");
    }

    #[test]
    fn open_fails_on_wrong_key_aad_nonce_or_ciphertext() {
        let k = key();
        let sealed = seal(&k, b"aad", b"hello").unwrap();
        assert!(open(&key(), &sealed.nonce, b"aad", &sealed.ciphertext).is_err());
        assert!(open(&k, &sealed.nonce, b"other", &sealed.ciphertext).is_err());

        let mut nonce = sealed.nonce;
        nonce[0] ^= 1;
        assert!(open(&k, &nonce, b"aad", &sealed.ciphertext).is_err());
        assert!(open(&k, &sealed.nonce[..23], b"aad", &sealed.ciphertext).is_err());

        let mut ct = sealed.ciphertext.clone();
        ct[0] ^= 1;
        assert!(open(&k, &sealed.nonce, b"aad", &ct).is_err());
    }

    #[test]
    fn nonces_are_unique_across_100k_encryptions() {
        let k = key();
        let mut seen = HashSet::with_capacity(100_000);
        for _ in 0..100_000 {
            assert!(seen.insert(seal(&k, b"", b"").unwrap().nonce));
        }
    }

    #[test]
    fn aad_layout_is_fixed_width() {
        let vault = Uuid::from_bytes([1; 16]);
        let item = Uuid::from_bytes([2; 16]);
        let aad = aad_item(SUITE_1, &vault, &item, 7);
        let mut expected = b"sarout/item/v1".to_vec();
        expected.extend_from_slice(&[1, 0]);
        expected.extend_from_slice(&[1; 16]);
        expected.extend_from_slice(&[2; 16]);
        expected.extend_from_slice(&[7, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(aad, expected);
        assert_ne!(
            aad_vault_key(SUITE_1, &vault),
            aad_vault_name(SUITE_1, &vault)
        );
    }

    #[test]
    fn kek_depends_on_password_secret_key_and_salt() {
        let sk = SecretKey::from_bytes([3; SecretKey::LEN]);
        let salt = [4; SALT_LEN];
        let kek = |pw: &str, sk: &SecretKey, salt: &[u8]| {
            *derive_kek(pw, sk, salt, &FAST).unwrap().expose_secret()
        };
        let base = kek("pw", &sk, &salt);
        assert_eq!(base, kek("pw", &sk, &salt));
        assert_ne!(base, kek("pw2", &sk, &salt));
        assert_ne!(
            base,
            kek("pw", &SecretKey::from_bytes([5; SecretKey::LEN]), &salt)
        );
        assert_ne!(base, kek("pw", &sk, &[6; SALT_LEN]));
    }

    #[test]
    fn password_is_nfkc_normalized() {
        let sk = SecretKey::from_bytes([3; SecretKey::LEN]);
        let salt = [4; SALT_LEN];
        // U+212B ANGSTROM SIGN and U+00C5 normalize to the same character.
        let a = derive_kek("\u{212B}", &sk, &salt, &FAST).unwrap();
        let b = derive_kek("\u{00C5}", &sk, &salt, &FAST).unwrap();
        assert_eq!(a.expose_secret(), b.expose_secret());
    }

    // docs/CRYPTO.md asks for ~0.5–1 s per unlock. Run: cargo test -p sarout-core --release -- --ignored --nocapture
    #[test]
    #[ignore = "benchmark: run in release mode"]
    fn benchmark_default_kdf() {
        let sk = SecretKey::from_bytes([3; SecretKey::LEN]);
        let start = std::time::Instant::now();
        derive_kek("pw", &sk, &[0; SALT_LEN], &KdfParams::DEFAULT).unwrap();
        println!("default KDF took {:?}", start.elapsed());
    }

    #[test]
    fn oversized_kdf_params_are_rejected() {
        let sk = SecretKey::from_bytes([3; SecretKey::LEN]);
        let huge = KdfParams {
            mem_kib: u32::MAX,
            ..FAST
        };
        assert!(matches!(
            derive_kek("pw", &sk, &[0; SALT_LEN], &huge),
            Err(Error::UnsupportedFormat)
        ));
    }
}
