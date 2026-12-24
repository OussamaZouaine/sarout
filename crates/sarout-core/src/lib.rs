#![deny(unsafe_code)]

mod account;
mod crypto;
mod error;
mod generator;
#[cfg(any(windows, test))]
mod hello;
mod item;
mod keystore;
mod origin;
mod secret_key;
mod vault;

pub use account::{
    DEFAULT_VAULT_NAME, MIN_MASTER_PASSWORD_CHARS, check_master_password, create_account,
};
pub use crypto::KdfParams;
pub use error::{Error, Result};
pub use generator::{CharacterOptions, GeneratorOptions, PassphraseOptions, generate};
pub use item::{Generated, Item, ItemData, Listing, Login, Note, PasswordChange, UnreadableItem};
#[cfg(windows)]
pub use keystore::{DpapiKeyStore, HelloChange};
pub use keystore::{KeyState, MemoryKeyStore, SecretKeyStore};
pub use origin::{PagePolicy, Site};
pub use secret_key::SecretKey;
pub use vault::{LockedVault, NewPassword, UnlockedVault, default_vault_path};
