use hkdf::Hkdf;
use secrecy::{ExposeSecret, ExposeSecretMut, SecretBox};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::error::{Error, Result};

/// The 128-bit Secret Key mixed into the KEK. `Debug` prints it redacted.
#[derive(Debug)]
pub struct SecretKey(SecretBox<[u8; SecretKey::LEN]>);

const PREFIX: &str = "SR1";
const ALPHABET: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
const KEY_CHARS: usize = 26;
const CHECK_CHARS: usize = 4;

impl SecretKey {
    pub const LEN: usize = 16;

    pub fn generate() -> Result<Self> {
        let mut inner = SecretBox::<[u8; Self::LEN]>::default();
        getrandom::fill(inner.expose_secret_mut())?;
        Ok(Self(inner))
    }

    pub fn from_bytes(bytes: [u8; Self::LEN]) -> Self {
        let mut bytes = Zeroizing::new(bytes);
        let mut inner = SecretBox::<[u8; Self::LEN]>::default();
        inner.expose_secret_mut().copy_from_slice(bytes.as_mut());
        Self(inner)
    }

    pub fn expose(&self) -> &[u8; Self::LEN] {
        self.0.expose_secret()
    }

    pub fn duplicate(&self) -> Self {
        Self::from_bytes(*self.expose())
    }

    /// Public fingerprint stored in `meta.secret_key_id`.
    pub fn id(&self) -> String {
        let mut out = [0u8; 8];
        Hkdf::<Sha256>::new(None, self.expose())
            .expand(b"sarout/secret-key-id/v1", &mut out)
            .expect("8 bytes is a valid HKDF-SHA256 output length");
        out.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Emergency-kit form: `SR1-` + 6 groups of 5 Crockford base32 characters.
    pub fn to_kit_string(&self) -> Zeroizing<String> {
        let mut chars = Zeroizing::new(String::with_capacity(KEY_CHARS + CHECK_CHARS));
        push_base32(self.expose(), KEY_CHARS, &mut chars);
        push_base32(&checksum_bytes(self.expose()), CHECK_CHARS, &mut chars);

        let mut out = Zeroizing::new(String::with_capacity(40));
        out.push_str(PREFIX);
        for (i, c) in chars.chars().enumerate() {
            if i % 5 == 0 {
                out.push('-');
            }
            out.push(c);
        }
        out
    }

    pub fn parse(input: &str) -> Result<Self> {
        let cleaned: Zeroizing<String> = Zeroizing::new(
            input
                .chars()
                .filter(|c| *c != '-' && !c.is_whitespace())
                .map(|c| c.to_ascii_uppercase())
                .collect(),
        );
        let body = cleaned
            .strip_prefix(PREFIX)
            .ok_or(Error::InvalidSecretKey)?;
        if body.len() != KEY_CHARS + CHECK_CHARS || !body.is_ascii() {
            return Err(Error::InvalidSecretKey);
        }

        let values: Zeroizing<Vec<u8>> = Zeroizing::new(
            body.bytes()
                .map(decode_char)
                .collect::<Option<_>>()
                .ok_or(Error::InvalidSecretKey)?,
        );
        let (key_values, check_values) = values.split_at(KEY_CHARS);

        let mut key = Zeroizing::new([0u8; Self::LEN]);
        // 26 characters carry 130 bits: the 128 key bits, then 2 padding bits that must be zero.
        for bit in 0..KEY_CHARS * 5 {
            let value = (key_values[bit / 5] >> (4 - bit % 5)) & 1;
            if bit < Self::LEN * 8 {
                key[bit / 8] |= value << (7 - bit % 8);
            } else if value != 0 {
                return Err(Error::InvalidSecretKey);
            }
        }

        let mut expected = String::with_capacity(CHECK_CHARS);
        push_base32(&checksum_bytes(&key), CHECK_CHARS, &mut expected);
        let actual: String = check_values
            .iter()
            .map(|v| ALPHABET[usize::from(*v)] as char)
            .collect();
        if actual != expected {
            return Err(Error::InvalidSecretKey);
        }
        Ok(Self::from_bytes(*key))
    }
}

fn checksum_bytes(key: &[u8; SecretKey::LEN]) -> [u8; 3] {
    let digest = Sha256::digest(key);
    [digest[0], digest[1], digest[2]]
}

/// Appends `chars` characters encoding the leading `5 * chars` bits of `bytes`, zero-padded past the end.
fn push_base32(bytes: &[u8], chars: usize, out: &mut String) {
    for i in 0..chars {
        let mut value = 0usize;
        for b in 0..5 {
            let bit = i * 5 + b;
            let set = bytes
                .get(bit / 8)
                .map_or(0, |byte| (byte >> (7 - bit % 8)) & 1);
            value = (value << 1) | usize::from(set);
        }
        out.push(ALPHABET[value] as char);
    }
}

fn decode_char(c: u8) -> Option<u8> {
    match c {
        b'O' => Some(0),
        b'I' | b'L' => Some(1),
        b'U' => None,
        _ => ALPHABET.iter().position(|a| *a == c).map(|p| p as u8),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SecretKey {
        SecretKey::from_bytes(*b"0123456789abcdef")
    }

    #[test]
    fn kit_string_round_trips() {
        for _ in 0..200 {
            let key = SecretKey::generate().unwrap();
            let kit = key.to_kit_string();
            assert_eq!(kit.len(), 3 + 6 * 6);
            assert!(kit.starts_with("SR1-"));
            assert_eq!(SecretKey::parse(&kit).unwrap().expose(), key.expose());
        }
    }

    #[test]
    fn parse_is_lenient_about_case_separators_and_crockford_lookalikes() {
        let key = sample();
        let kit = key.to_kit_string();
        let messy = format!(" {} ", kit.to_ascii_lowercase().replace('-', " "));
        assert_eq!(SecretKey::parse(&messy).unwrap().expose(), key.expose());

        let canonical = kit.replace('-', "");
        let lookalike: String = canonical[3..]
            .chars()
            .map(|c| match c {
                '0' => 'O',
                '1' => 'l',
                c => c,
            })
            .collect();
        let parsed = SecretKey::parse(&format!("SR1{lookalike}")).unwrap();
        assert_eq!(parsed.expose(), key.expose());
    }

    #[test]
    fn one_wrong_character_is_rejected() {
        let kit = sample().to_kit_string().replace('-', "");
        for i in 3..kit.len() {
            let original = kit.as_bytes()[i];
            for replacement in ALPHABET.iter().filter(|c| **c != original) {
                let mut typo = kit.clone().into_bytes();
                typo[i] = *replacement;
                let typo = String::from_utf8(typo).unwrap();
                assert!(SecretKey::parse(&typo).is_err(), "typo at {i} was accepted");
            }
        }
    }

    #[test]
    fn malformed_input_is_rejected() {
        let kit = sample().to_kit_string().replace('-', "");
        for bad in [
            String::new(),
            kit[3..].to_string(),
            format!("SR2{}", &kit[3..]),
            kit[..kit.len() - 1].to_string(),
            format!("{kit}0"),
            format!("SR1{}U", &kit[4..]),
            format!("SR1{}é", &kit[5..]),
        ] {
            assert!(SecretKey::parse(&bad).is_err(), "accepted {bad:?}");
        }
    }

    #[test]
    fn nonzero_padding_bits_are_rejected() {
        let kit = sample().to_kit_string().replace('-', "");
        let mut bytes = kit.into_bytes();
        // Character 26 (index 3 + 25) holds the last 3 key bits and the 2 padding bits.
        let last = 3 + KEY_CHARS - 1;
        let value = decode_char(bytes[last]).unwrap() | 0b01;
        bytes[last] = ALPHABET[usize::from(value)];
        assert!(SecretKey::parse(&String::from_utf8(bytes).unwrap()).is_err());
    }

    #[test]
    fn id_is_stable_hex_and_depends_on_the_key() {
        let id = sample().id();
        assert_eq!(id.len(), 16);
        assert!(id.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(id, sample().id());
        assert_ne!(id, SecretKey::from_bytes([0; 16]).id());
    }
}
