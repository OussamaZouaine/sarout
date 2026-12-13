#![deny(unsafe_code)]

mod error;
mod keystore;
mod secret_key;

pub use error::{Error, Result};
#[cfg(windows)]
pub use keystore::DpapiKeyStore;
pub use keystore::{MemoryKeyStore, SecretKeyStore};
pub use secret_key::SecretKey;
