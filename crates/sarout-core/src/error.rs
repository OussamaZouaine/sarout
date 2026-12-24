use uuid::Uuid;

/// Errors never carry secrets: no passwords, keys or item plaintext (docs/PLAN.md, security rule 2).
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("wrong master password or Secret Key")]
    WrongCredentials,
    #[error("this vault was created with a different Secret Key")]
    WrongSecretKey,
    #[error("invalid Secret Key: check it against your emergency kit")]
    InvalidSecretKey,
    #[error("no Secret Key is stored on this device")]
    MissingSecretKey,
    #[error("this Windows account can't read the stored Secret Key")]
    UnreadableSecretKey,
    #[error("Windows Hello was cancelled")]
    HelloCancelled,
    #[error("Windows Hello can't open the Secret Key any more: use your emergency kit")]
    HelloUnavailable,
    #[error("Windows Hello failed: try again")]
    HelloFailed,
    #[error("item {0} failed to decrypt")]
    ItemCorrupted(Uuid),
    #[error("vault {0} failed to decrypt")]
    VaultCorrupted(Uuid),
    #[error("item {0} not found")]
    ItemNotFound(Uuid),
    #[error("vault {0} not found")]
    VaultNotFound(Uuid),
    #[error(
        "the master password must be at least {} characters",
        crate::MIN_MASTER_PASSWORD_CHARS
    )]
    WeakPassword,
    #[error("a vault already exists at this path")]
    AlreadyExists,
    #[error("choose another file: that one is the vault itself")]
    BackupOverVault,
    #[error("not a Sarout vault, or an unsupported format or parameters")]
    UnsupportedFormat,
    #[error("the operating system's random number generator failed")]
    Random,
    #[error("key derivation failed")]
    Kdf,
    #[error("encryption failed")]
    Encrypt,
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Secret Key storage failed: {0}")]
    KeyStore(String),
    #[error("invalid generator options: {0}")]
    InvalidGeneratorOptions(&'static str),
    #[error("Sarout can't fill on this page: {0}")]
    UnsupportedPage(&'static str),
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl From<getrandom::Error> for Error {
    fn from(_: getrandom::Error) -> Self {
        Error::Random
    }
}
