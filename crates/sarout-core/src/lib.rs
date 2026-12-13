#![deny(unsafe_code)]

mod crypto;
mod error;
mod keystore;
mod secret_key;

pub use crypto::KdfParams;
pub use error::{Error, Result};
#[cfg(windows)]
pub use keystore::DpapiKeyStore;
pub use keystore::{MemoryKeyStore, SecretKeyStore};
pub use secret_key::SecretKey;
