#![deny(unsafe_code)]

mod crypto;
mod error;
mod item;
mod keystore;
mod secret_key;
mod vault;

pub use crypto::KdfParams;
pub use error::{Error, Result};
pub use item::{Item, ItemData, Login, Note, PasswordChange};
#[cfg(windows)]
pub use keystore::DpapiKeyStore;
pub use keystore::{MemoryKeyStore, SecretKeyStore};
pub use secret_key::SecretKey;
pub use vault::{LockedVault, UnlockedVault};
