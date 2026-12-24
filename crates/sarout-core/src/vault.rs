use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, params};
use secrecy::ExposeSecret;
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::crypto::{
    self, KdfParams, Key, SALT_LEN, SUITE_1, aad_item, aad_vault_key, aad_vault_name,
};
use crate::error::{Error, Result};
use crate::item::{Item, ItemData, Listing, PasswordChange, UnreadableItem};
use crate::secret_key::SecretKey;

const FORMAT_VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE meta (
  id               INTEGER PRIMARY KEY CHECK (id = 1),
  format_version   INTEGER NOT NULL,
  suite            INTEGER NOT NULL,
  kdf_salt         BLOB    NOT NULL,
  kdf_mem_kib      INTEGER NOT NULL,
  kdf_iterations   INTEGER NOT NULL,
  kdf_parallelism  INTEGER NOT NULL,
  secret_key_id    TEXT    NOT NULL,
  created_at       INTEGER NOT NULL
);
CREATE TABLE vaults (
  id               TEXT PRIMARY KEY,
  suite            INTEGER NOT NULL,
  key_nonce        BLOB NOT NULL,
  wrapped_key      BLOB NOT NULL,
  name_nonce       BLOB NOT NULL,
  name_ct          BLOB NOT NULL,
  revision         INTEGER NOT NULL DEFAULT 1,
  updated_at       INTEGER NOT NULL,
  deleted          INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE items (
  id               TEXT PRIMARY KEY,
  vault_id         TEXT NOT NULL REFERENCES vaults(id),
  suite            INTEGER NOT NULL,
  revision         INTEGER NOT NULL DEFAULT 1,
  updated_at       INTEGER NOT NULL,
  deleted          INTEGER NOT NULL DEFAULT 0,
  nonce            BLOB,
  ciphertext       BLOB
);
";

/// `%APPDATA%\Sarout\vault.db`, next to the Secret Key file. `None` if `APPDATA` is not set.
pub fn default_vault_path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("Sarout")
            .join("vault.db"),
    )
}

/// A vault file whose keys are not in memory.
#[derive(Debug, Clone)]
pub struct LockedVault {
    path: PathBuf,
}

/// A vault file with its vault keys in memory. Dropping it, or calling [`UnlockedVault::lock`], zeroizes them.
#[derive(Debug)]
pub struct UnlockedVault {
    path: PathBuf,
    conn: Connection,
    keys: HashMap<Uuid, Key>,
}

/// A key-encryption key derived from a new master password, not yet in use. Zeroized on drop.
#[derive(Debug)]
pub struct NewPassword {
    kek: Key,
    salt: [u8; SALT_LEN],
    params: KdfParams,
}

impl NewPassword {
    fn derive(password: &str, secret_key: &SecretKey, params: KdfParams) -> Result<Self> {
        let salt = crypto::random_array::<SALT_LEN>()?;
        let kek = crypto::derive_kek(password, secret_key, &salt, &params)?;
        Ok(Self { kek, salt, params })
    }
}

#[derive(Debug, Clone, Copy)]
struct Meta {
    salt: [u8; SALT_LEN],
    params: KdfParams,
}

impl LockedVault {
    /// Creates a new vault file with one vault in it. Fails if the file already exists.
    pub fn create(
        path: impl AsRef<Path>,
        password: &str,
        secret_key: &SecretKey,
        params: KdfParams,
        vault_name: &str,
    ) -> Result<UnlockedVault> {
        let path = path.as_ref();
        // Fails fast before the slow KDF; persist_noclobber below is what actually guards against overwriting.
        if path.exists() {
            return Err(Error::AlreadyExists);
        }
        let dir = parent_dir(path);
        // Built in a temp file and moved into place last, so a failure part-way never leaves a broken vault.
        // The TempPath deletes the file if anything below returns early.
        let tmp = tempfile::Builder::new()
            .prefix(".sarout-new-")
            .tempfile_in(dir)?
            .into_temp_path();
        let (vault_id, vault_key) = Self::build(&tmp, password, secret_key, params, vault_name)?;
        persist_new(tmp, path)?;

        Ok(UnlockedVault {
            path: path.to_path_buf(),
            conn: connect(path)?,
            keys: HashMap::from([(vault_id, vault_key)]),
        })
    }

    // Closes its connection before returning, so the file can be renamed on Windows.
    fn build(
        tmp: &Path,
        password: &str,
        secret_key: &SecretKey,
        params: KdfParams,
        vault_name: &str,
    ) -> Result<(Uuid, Key)> {
        let mut conn = Connection::open_with_flags(tmp, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        conn.pragma_update(None, "foreign_keys", true)?;

        let salt = crypto::random_array::<SALT_LEN>()?;
        let kek = crypto::derive_kek(password, secret_key, &salt, &params)?;
        let vault_key = crypto::random_key()?;
        let vault_id = Uuid::new_v4();

        let tx = conn.transaction()?;
        tx.execute_batch(SCHEMA)?;
        tx.execute(
            "INSERT INTO meta (id, format_version, suite, kdf_salt, kdf_mem_kib, kdf_iterations,
                               kdf_parallelism, secret_key_id, created_at)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                FORMAT_VERSION,
                SUITE_1,
                salt,
                params.mem_kib,
                params.iterations,
                params.parallelism,
                secret_key.id(),
                now_ms()
            ],
        )?;
        insert_vault(&tx, &kek, &vault_id, &vault_key, vault_name)?;
        tx.commit()?;
        conn.close().map_err(|(_, e)| Error::Database(e))?;
        Ok((vault_id, vault_key))
    }

    /// Opens an existing vault file without unlocking it.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref().to_path_buf();
        let conn = connect(&path)?;
        read_meta(&conn)?;
        Ok(Self { path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a copy of the vault file to `dest`, replacing a file already there. Everything in it
    /// stays encrypted as it is here: opening it needs the current password and the Secret Key.
    // On the locked type because it needs no keys: a slow disk then never holds up a lock.
    pub fn backup_to(&self, dest: &Path) -> Result<()> {
        if let (Ok(a), Ok(b)) = (dest.canonicalize(), self.path.canonicalize())
            && a == b
        {
            return Err(Error::BackupOverVault);
        }
        // Written next to `dest` and moved over it last, so a failure (a full USB stick) keeps the
        // previous backup.
        let tmp = tempfile::Builder::new()
            .prefix(".sarout-backup-")
            .tempfile_in(parent_dir(dest))?
            .into_temp_path();
        let target = tmp.to_str().ok_or(Error::UnsupportedFormat)?;
        // Not a file copy: this reads one consistent state and leaves out remains of deleted rows.
        connect(&self.path)?.execute("VACUUM INTO ?1", [target])?;
        // VACUUM INTO does not flush its output to the disk.
        std::fs::File::options()
            .write(true)
            .open(&tmp)?
            .sync_all()?;
        tmp.persist(dest).map_err(|e| Error::Io(e.error))
    }

    /// Puts a copy of `backup` at `path`, which must not exist yet. With `secret_key`, refuses a
    /// backup made under another one, which that key could never open.
    pub fn restore(
        backup: &Path,
        path: &Path,
        secret_key: Option<&SecretKey>,
    ) -> Result<LockedVault> {
        if path.exists() {
            return Err(Error::AlreadyExists);
        }
        // Looked at first so that picking some huge unrelated file fails before it is copied.
        let source = Connection::open_with_flags(backup, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| Error::UnsupportedFormat)?;
        read_meta(&source)?;
        drop(source);
        let dir = parent_dir(path);
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::Builder::new()
            .prefix(".sarout-restore-")
            .tempfile_in(dir)?;
        // Not fs::copy: it would carry over a read-only attribute.
        std::io::copy(&mut std::fs::File::open(backup)?, &mut tmp)?;
        tmp.as_file().sync_all()?;
        let tmp = tmp.into_temp_path();
        {
            // The copy is checked, not the original, so what was checked is what gets installed.
            let conn = connect(&tmp)?;
            read_meta(&conn)?;
            let check: String = conn
                .query_row("PRAGMA quick_check(1)", [], |r| r.get(0))
                .map_err(|_| Error::UnsupportedFormat)?;
            if check != "ok" {
                return Err(Error::UnsupportedFormat);
            }
            if let Some(key) = secret_key {
                check_secret_key_id(&conn, key)?;
            }
        }
        persist_new(tmp, path)?;
        Ok(Self {
            path: path.to_path_buf(),
        })
    }

    /// Unlocks the vault. If its KDF parameters are below `kdf_target`, re-wraps the vault keys with stronger ones.
    pub fn unlock(
        &self,
        password: &str,
        secret_key: &SecretKey,
        kdf_target: &KdfParams,
    ) -> Result<UnlockedVault> {
        let conn = connect(&self.path)?;
        let meta = read_meta(&conn)?;
        check_secret_key_id(&conn, secret_key)?;
        let kek = crypto::derive_kek(password, secret_key, &meta.salt, &meta.params)?;

        let rows = {
            let mut stmt = conn.prepare(
                "SELECT id, suite, key_nonce, wrapped_key FROM vaults WHERE deleted = 0 ORDER BY rowid",
            )?;
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, Vec<u8>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        if rows.is_empty() {
            return Err(Error::UnsupportedFormat);
        }

        let mut keys = HashMap::new();
        let mut failed = Vec::new();
        for (id, suite, nonce, wrapped) in rows {
            let id = parse_uuid(&id)?;
            if suite != i64::from(SUITE_1) {
                return Err(Error::UnsupportedFormat);
            }
            match crypto::open(&kek, &nonce, &aad_vault_key(SUITE_1, &id), &wrapped)
                .and_then(|plain| crypto::key_from_plaintext(&plain))
            {
                Ok(key) => {
                    keys.insert(id, key);
                }
                Err(_) => failed.push(id),
            }
        }
        // None unwrap: the KEK is wrong. Some unwrap: the KEK is right and the failing rows were tampered with.
        if keys.is_empty() {
            return Err(Error::WrongCredentials);
        }
        if let Some(id) = failed.first() {
            return Err(Error::VaultCorrupted(*id));
        }

        let mut vault = UnlockedVault {
            path: self.path.clone(),
            conn,
            keys,
        };
        vault.vaults()?;
        if meta.params.is_below(kdf_target) {
            let params = meta.params.max(kdf_target);
            vault.apply_password(NewPassword::derive(password, secret_key, params)?)?;
        }
        Ok(vault)
    }
}

impl UnlockedVault {
    pub fn lock(self) -> LockedVault {
        LockedVault { path: self.path }
    }

    /// The vaults in this file as `(id, name)`, oldest first.
    pub fn vaults(&self) -> Result<Vec<(Uuid, String)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name_nonce, name_ct FROM vaults WHERE deleted = 0 ORDER BY rowid",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Vec<u8>>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.into_iter()
            .map(|(id, nonce, ct)| {
                let id = parse_uuid(&id)?;
                let key = self.keys.get(&id).ok_or(Error::VaultCorrupted(id))?;
                let name = crypto::open(key, &nonce, &aad_vault_name(SUITE_1, &id), &ct)
                    .map_err(|_| Error::VaultCorrupted(id))?;
                let name =
                    String::from_utf8(name.to_vec()).map_err(|_| Error::VaultCorrupted(id))?;
                Ok((id, name))
            })
            .collect()
    }

    pub fn add_item(&mut self, vault_id: Uuid, data: &ItemData) -> Result<Uuid> {
        self.insert(vault_id, data)
    }

    /// All of them or none, so a failure can't leave half an import behind.
    pub fn add_items(&mut self, vault_id: Uuid, items: &[ItemData]) -> Result<()> {
        // Rolled back when dropped without a commit.
        let transaction = self.conn.unchecked_transaction()?;
        for data in items {
            self.insert(vault_id, data)?;
        }
        transaction.commit()?;
        Ok(())
    }

    fn insert(&self, vault_id: Uuid, data: &ItemData) -> Result<Uuid> {
        let key = self
            .keys
            .get(&vault_id)
            .ok_or(Error::VaultNotFound(vault_id))?;
        let id = Uuid::new_v4();
        let sealed = seal_item(key, &vault_id, &id, 1, data)?;
        self.conn.execute(
            "INSERT INTO items (id, vault_id, suite, revision, updated_at, deleted, nonce, ciphertext)
             VALUES (?1, ?2, ?3, 1, ?4, 0, ?5, ?6)",
            params![
                id.to_string(),
                vault_id.to_string(),
                SUITE_1,
                now_ms(),
                sealed.nonce,
                sealed.ciphertext
            ],
        )?;
        Ok(id)
    }

    pub fn get_item(&self, id: Uuid) -> Result<Item> {
        let row = self
            .conn
            .query_row(
                "SELECT vault_id, suite, revision, updated_at, deleted, nonce, ciphertext
                 FROM items WHERE id = ?1",
                [id.to_string()],
                ItemRow::from_row,
            )
            .optional()?
            .ok_or(Error::ItemNotFound(id))?;
        if row.deleted {
            return Err(Error::ItemNotFound(id));
        }
        self.decrypt(id, row)
    }

    /// Every live item, oldest first. Items that can't be read are listed apart, so one damaged row
    /// doesn't hide the others.
    pub fn list_items(&self) -> Result<Listing> {
        let mut stmt = self.conn.prepare(
            "SELECT id, vault_id, suite, revision, updated_at, deleted, nonce, ciphertext
             FROM items WHERE deleted = 0 ORDER BY rowid",
        )?;
        let mut listing = Listing::default();
        let mut rows = stmt.query([])?;
        // An error from next() is the database failing, not one row, so it still fails the listing.
        while let Some(r) = rows.next()? {
            // An id that isn't text gets a stand-in, so callers can still tell the rows apart.
            let id: String = r
                .get(0)
                .unwrap_or_else(|_| format!("unknown-{}", listing.unreadable.len() + 1));
            let item = ItemRow::from_row_at(r, 1)
                .map_err(Error::from)
                .and_then(|row| self.decrypt(parse_uuid(&id)?, row));
            match item {
                Ok(item) => listing.items.push(item),
                Err(_) => listing.unreadable.push(UnreadableItem {
                    id,
                    updated_at: r.get(4).ok(),
                }),
            }
        }
        Ok(listing)
    }

    /// Replaces an item's data and bumps its revision. A changed login password is kept in its history.
    pub fn update_item(&mut self, id: Uuid, data: &ItemData) -> Result<()> {
        let current = self.get_item(id)?;
        let mut data = data.clone();
        // Stored history and unknown fields win over the caller's copy, so an update built from a fresh
        // Login or Note can't erase them.
        match (&current.data, &mut data) {
            (ItemData::Login(old), ItemData::Login(new)) => keep_extra(&old.extra, &mut new.extra),
            (ItemData::Note(old), ItemData::Note(new)) => keep_extra(&old.extra, &mut new.extra),
            (ItemData::Generated(old), ItemData::Generated(new)) => {
                keep_extra(&old.extra, &mut new.extra)
            }
            _ => {}
        }
        if let (ItemData::Login(old), ItemData::Login(new)) = (&current.data, &mut data) {
            new.password_history = old.password_history.clone();
            if old.password != new.password && !old.password.is_empty() {
                new.password_history.push(PasswordChange {
                    password: old.password.clone(),
                    changed_at: now_ms(),
                });
            }
        }

        let key = self
            .keys
            .get(&current.vault_id)
            .ok_or(Error::VaultNotFound(current.vault_id))?;
        let revision = current.revision + 1;
        let sealed = seal_item(key, &current.vault_id, &id, revision, &data)?;
        let changed = self.conn.execute(
            "UPDATE items SET revision = ?1, updated_at = ?2, nonce = ?3, ciphertext = ?4
             WHERE id = ?5 AND revision = ?6 AND deleted = 0",
            params![
                to_db_revision(revision)?,
                now_ms(),
                sealed.nonce,
                sealed.ciphertext,
                id.to_string(),
                to_db_revision(current.revision)?
            ],
        )?;
        if changed != 1 {
            return Err(Error::ItemNotFound(id));
        }
        Ok(())
    }

    /// Tombstones an item: the row stays (for sync) with its ciphertext removed.
    // Doesn't decrypt first, so an item that fails to decrypt can still be deleted.
    pub fn delete_item(&mut self, id: Uuid) -> Result<()> {
        let changed = self.conn.execute(
            "UPDATE items SET deleted = 1, nonce = NULL, ciphertext = NULL,
                              revision = revision + 1, updated_at = ?1
             WHERE id = ?2 AND deleted = 0",
            params![now_ms(), id.to_string()],
        )?;
        if changed != 1 {
            return Err(Error::ItemNotFound(id));
        }
        Ok(())
    }

    /// Re-wraps the vault keys under a new password and salt. Items are untouched, and the KDF
    /// parameters never go below the stored ones.
    pub fn change_password(
        &mut self,
        new_password: &str,
        secret_key: &SecretKey,
        params: KdfParams,
    ) -> Result<()> {
        let new = self.prepare_password(new_password, secret_key, params)?;
        self.apply_password(new)
    }

    /// The slow half of [`Self::change_password`]: runs the KDF and writes nothing, so a caller can
    /// still call the change off.
    pub fn prepare_password(
        &self,
        new_password: &str,
        secret_key: &SecretKey,
        params: KdfParams,
    ) -> Result<NewPassword> {
        check_secret_key_id(&self.conn, secret_key)?;
        let params = read_meta(&self.conn)?.params.max(&params);
        NewPassword::derive(new_password, secret_key, params)
    }

    pub fn apply_password(&mut self, new: NewPassword) -> Result<()> {
        let NewPassword { kek, salt, params } = new;
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE meta SET kdf_salt = ?1, kdf_mem_kib = ?2, kdf_iterations = ?3, kdf_parallelism = ?4
             WHERE id = 1",
            params![salt, params.mem_kib, params.iterations, params.parallelism],
        )?;
        for (id, key) in &self.keys {
            let sealed = crypto::seal(&kek, &aad_vault_key(SUITE_1, id), key.expose_secret())?;
            tx.execute(
                "UPDATE vaults SET key_nonce = ?1, wrapped_key = ?2, revision = revision + 1, updated_at = ?3
                 WHERE id = ?4",
                params![sealed.nonce, sealed.ciphertext, now_ms(), id.to_string()],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    fn decrypt(&self, id: Uuid, row: ItemRow) -> Result<Item> {
        let vault_id = parse_uuid(&row.vault_id)?;
        if row.suite != i64::from(SUITE_1) {
            return Err(Error::UnsupportedFormat);
        }
        let key = self.keys.get(&vault_id).ok_or(Error::ItemCorrupted(id))?;
        let revision = u64::try_from(row.revision).map_err(|_| Error::ItemCorrupted(id))?;
        let (Some(nonce), Some(ct)) = (row.nonce, row.ciphertext) else {
            return Err(Error::ItemCorrupted(id));
        };
        let plain = crypto::open(
            key,
            &nonce,
            &aad_item(SUITE_1, &vault_id, &id, revision),
            &ct,
        )
        .map_err(|_| Error::ItemCorrupted(id))?;
        // serde_json errors can quote the offending value, so the parse error is dropped, not wrapped.
        let data: ItemData =
            serde_json::from_slice(&plain).map_err(|_| Error::ItemCorrupted(id))?;
        Ok(Item {
            id,
            vault_id,
            revision,
            updated_at: row.updated_at,
            data,
        })
    }
}

struct ItemRow {
    vault_id: String,
    suite: i64,
    revision: i64,
    updated_at: i64,
    deleted: bool,
    nonce: Option<Vec<u8>>,
    ciphertext: Option<Vec<u8>>,
}

impl ItemRow {
    fn from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Self::from_row_at(r, 0)
    }

    fn from_row_at(r: &rusqlite::Row<'_>, at: usize) -> rusqlite::Result<Self> {
        Ok(Self {
            vault_id: r.get(at)?,
            suite: r.get(at + 1)?,
            revision: r.get(at + 2)?,
            updated_at: r.get(at + 3)?,
            deleted: r.get(at + 4)?,
            nonce: r.get(at + 5)?,
            ciphertext: r.get(at + 6)?,
        })
    }
}

fn parent_dir(path: &Path) -> &Path {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => dir,
        _ => Path::new("."),
    }
}

fn persist_new(tmp: tempfile::TempPath, path: &Path) -> Result<()> {
    if path.exists() {
        return Err(Error::AlreadyExists);
    }
    // A crash can leave the journal of a vault that is gone now. SQLite would replay it into the new
    // file and corrupt it. Moved, not deleted: the old vault may be recoverable with it.
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut stray = path.as_os_str().to_owned();
        stray.push(suffix);
        let mut aside = stray.clone();
        aside.push(format!(".old-{}", now_ms()));
        match std::fs::rename(&stray, &aside) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    tmp.persist_noclobber(path).map_err(|e| {
        if e.error.kind() == std::io::ErrorKind::AlreadyExists {
            Error::AlreadyExists
        } else {
            Error::Io(e.error)
        }
    })
}

fn connect(path: &Path) -> Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)
        .map_err(|_| Error::UnsupportedFormat)?;
    conn.pragma_update(None, "foreign_keys", true)?;
    Ok(conn)
}

fn read_meta(conn: &Connection) -> Result<Meta> {
    let row = conn
        .query_row(
            "SELECT format_version, suite, kdf_salt, kdf_mem_kib, kdf_iterations, kdf_parallelism
             FROM meta WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, Vec<u8>>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            },
        )
        .map_err(|_| Error::UnsupportedFormat)?;
    let (format_version, suite, salt, mem, iterations, parallelism) = row;
    if format_version != FORMAT_VERSION || suite != i64::from(SUITE_1) {
        return Err(Error::UnsupportedFormat);
    }
    let to_u32 = |v: i64| u32::try_from(v).map_err(|_| Error::UnsupportedFormat);
    Ok(Meta {
        salt: salt.try_into().map_err(|_| Error::UnsupportedFormat)?,
        params: KdfParams {
            mem_kib: to_u32(mem)?,
            iterations: to_u32(iterations)?,
            parallelism: to_u32(parallelism)?,
        },
    })
}

fn check_secret_key_id(conn: &Connection, secret_key: &SecretKey) -> Result<()> {
    let stored: String = conn
        .query_row("SELECT secret_key_id FROM meta WHERE id = 1", [], |r| {
            r.get(0)
        })
        .map_err(|_| Error::UnsupportedFormat)?;
    if stored != secret_key.id() {
        return Err(Error::WrongSecretKey);
    }
    Ok(())
}

fn insert_vault(
    tx: &Transaction<'_>,
    kek: &Key,
    vault_id: &Uuid,
    vault_key: &Key,
    name: &str,
) -> Result<()> {
    let wrapped = crypto::seal(
        kek,
        &aad_vault_key(SUITE_1, vault_id),
        vault_key.expose_secret(),
    )?;
    let name_ct = crypto::seal(
        vault_key,
        &aad_vault_name(SUITE_1, vault_id),
        name.as_bytes(),
    )?;
    tx.execute(
        "INSERT INTO vaults (id, suite, key_nonce, wrapped_key, name_nonce, name_ct, revision, updated_at, deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, ?7, 0)",
        params![
            vault_id.to_string(),
            SUITE_1,
            wrapped.nonce,
            wrapped.ciphertext,
            name_ct.nonce,
            name_ct.ciphertext,
            now_ms()
        ],
    )?;
    Ok(())
}

fn seal_item(
    key: &Key,
    vault_id: &Uuid,
    item_id: &Uuid,
    revision: u64,
    data: &ItemData,
) -> Result<crypto::Sealed> {
    let json = Zeroizing::new(serde_json::to_vec(data).map_err(|_| Error::Encrypt)?);
    crypto::seal(key, &aad_item(SUITE_1, vault_id, item_id, revision), &json)
}

fn keep_extra(
    old: &serde_json::Map<String, serde_json::Value>,
    new: &mut serde_json::Map<String, serde_json::Value>,
) {
    for (k, v) in old {
        new.entry(k.clone()).or_insert_with(|| v.clone());
    }
}

fn parse_uuid(s: &str) -> Result<Uuid> {
    Uuid::parse_str(s).map_err(|_| Error::UnsupportedFormat)
}

fn to_db_revision(revision: u64) -> Result<i64> {
    i64::try_from(revision).map_err(|_| Error::UnsupportedFormat)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::TEST_KDF;
    use crate::item::{Login, Note};

    const PASSWORD: &str = "correct horse battery staple";
    const SENTINEL: &str = "SENTINEL-7f3a9c-do-not-leak";

    struct Fixture {
        _dir: tempfile::TempDir,
        path: PathBuf,
        secret_key: SecretKey,
        vault: UnlockedVault,
        vault_id: Uuid,
    }

    fn fixture() -> Fixture {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let secret_key = SecretKey::generate().unwrap();
        let vault =
            LockedVault::create(&path, PASSWORD, &secret_key, TEST_KDF, "Personal").unwrap();
        let vault_id = vault.vaults().unwrap()[0].0;
        Fixture {
            _dir: dir,
            path,
            secret_key,
            vault,
            vault_id,
        }
    }

    fn login(title: &str, password: &str) -> ItemData {
        let mut login = Login::default();
        login.title = title.into();
        login.urls = vec!["https://example.com".into()];
        login.username = "example-user".into();
        login.password = password.into();
        ItemData::Login(login)
    }

    fn note(title: &str) -> ItemData {
        let mut note = Note::default();
        note.title = title.into();
        note.notes = "fake note".into();
        ItemData::Note(note)
    }

    fn locked(f: &Fixture) -> LockedVault {
        LockedVault::open(&f.path).unwrap()
    }

    fn reopen(f: &Fixture) -> Result<UnlockedVault> {
        LockedVault::open(&f.path)?.unlock(PASSWORD, &f.secret_key, &TEST_KDF)
    }

    /// Adds another vault wrapped under the same KEK, so tests can swap rows between vaults.
    fn add_vault(f: &mut Fixture, name: &str) -> Uuid {
        let meta = read_meta(&f.vault.conn).unwrap();
        let kek = crypto::derive_kek(PASSWORD, &f.secret_key, &meta.salt, &meta.params).unwrap();
        let id = Uuid::new_v4();
        let key = crypto::random_key().unwrap();
        let tx = f.vault.conn.transaction().unwrap();
        insert_vault(&tx, &kek, &id, &key, name).unwrap();
        tx.commit().unwrap();
        f.vault.keys.insert(id, key);
        id
    }

    fn sql(f: &Fixture, statement: &str) {
        f.vault.conn.execute_batch(statement).unwrap();
    }

    #[test]
    fn create_add_lock_unlock_read_round_trip() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw-a")).unwrap();
        let b = f.vault.add_item(f.vault_id, &note("B")).unwrap();
        let before = f.vault.list_items().unwrap().items;

        let locked = f.vault.lock();
        let reopened = locked.unlock(PASSWORD, &f.secret_key, &TEST_KDF).unwrap();
        let after = reopened.list_items().unwrap().items;

        assert_eq!(after.len(), 2);
        assert_eq!(after.iter().map(|i| i.id).collect::<Vec<_>>(), vec![a, b]);
        for (x, y) in before.iter().zip(&after) {
            assert_eq!(x.data, y.data);
            assert_eq!(x.revision, 1);
        }
        assert_eq!(reopened.vaults().unwrap()[0].1, "Personal");
    }

    #[test]
    fn wrong_password_and_wrong_secret_key_fail() {
        let f = fixture();
        let locked = LockedVault::open(&f.path).unwrap();
        assert!(matches!(
            locked.unlock("wrong", &f.secret_key, &TEST_KDF),
            Err(Error::WrongCredentials)
        ));
        let other = SecretKey::generate().unwrap();
        assert!(matches!(
            locked.unlock(PASSWORD, &other, &TEST_KDF),
            Err(Error::WrongSecretKey)
        ));
    }

    #[test]
    fn right_id_but_wrong_secret_key_bytes_fail_as_wrong_credentials() {
        let f = fixture();
        // A forged meta.secret_key_id gets past the fast check; the KEK must still be wrong.
        let other = SecretKey::generate().unwrap();
        sql(
            &f,
            &format!("UPDATE meta SET secret_key_id = '{}'", other.id()),
        );
        assert!(matches!(
            LockedVault::open(&f.path)
                .unwrap()
                .unlock(PASSWORD, &other, &TEST_KDF),
            Err(Error::WrongCredentials)
        ));
    }

    #[test]
    fn tampered_item_ciphertext_or_nonce_fails() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        let b = f.vault.add_item(f.vault_id, &login("B", "pw")).unwrap();
        sql(
            &f,
            &format!(
                "UPDATE items SET ciphertext = CAST(zeroblob(length(ciphertext)) AS BLOB) WHERE id = '{a}';
                 UPDATE items SET nonce = zeroblob(24) WHERE id = '{b}';"
            ),
        );
        assert!(matches!(f.vault.get_item(a), Err(Error::ItemCorrupted(id)) if id == a));
        assert!(matches!(f.vault.get_item(b), Err(Error::ItemCorrupted(id)) if id == b));
    }

    #[test]
    fn list_keeps_readable_items_and_reports_the_rest() {
        let mut f = fixture();
        let [first, bad_nonce, bad_type, bad_suite, bad_id, blob_id, last] =
            ["first", "nonce", "type", "suite", "id", "blob", "last"]
                .map(|title| f.vault.add_item(f.vault_id, &login(title, "pw")).unwrap());
        sql(
            &f,
            &format!(
                "UPDATE items SET nonce = zeroblob(24) WHERE id = '{bad_nonce}';
                 UPDATE items SET revision = 'x' WHERE id = '{bad_type}';
                 UPDATE items SET suite = 99 WHERE id = '{bad_suite}';
                 UPDATE items SET id = 'not-a-uuid' WHERE id = '{bad_id}';
                 UPDATE items SET id = x'00' WHERE id = '{blob_id}';"
            ),
        );

        let listing = f.vault.list_items().unwrap();

        let readable: Vec<Uuid> = listing.items.iter().map(|i| i.id).collect();
        assert_eq!(readable, [first, last]);
        let unreadable: Vec<&str> = listing.unreadable.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(
            unreadable,
            [
                bad_nonce.to_string().as_str(),
                bad_type.to_string().as_str(),
                bad_suite.to_string().as_str(),
                "not-a-uuid",
                "unknown-5"
            ]
        );
        assert!(listing.unreadable.iter().all(|i| i.updated_at.is_some()));
    }

    #[test]
    fn swapped_item_rows_fail() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw-a")).unwrap();
        let b = f.vault.add_item(f.vault_id, &login("B", "pw-b")).unwrap();
        sql(
            &f,
            &format!(
                "CREATE TEMP TABLE t AS SELECT id, nonce, ciphertext FROM items;
                 UPDATE items SET nonce = (SELECT nonce FROM t WHERE id = '{b}'),
                                  ciphertext = (SELECT ciphertext FROM t WHERE id = '{b}') WHERE id = '{a}';
                 UPDATE items SET nonce = (SELECT nonce FROM t WHERE id = '{a}'),
                                  ciphertext = (SELECT ciphertext FROM t WHERE id = '{a}') WHERE id = '{b}';"
            ),
        );
        assert!(matches!(f.vault.get_item(a), Err(Error::ItemCorrupted(_))));
        assert!(matches!(f.vault.get_item(b), Err(Error::ItemCorrupted(_))));
    }

    #[test]
    fn item_moved_to_another_vault_fails() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        let other = add_vault(&mut f, "Other");
        sql(
            &f,
            &format!("UPDATE items SET vault_id = '{other}' WHERE id = '{a}'"),
        );
        assert!(matches!(f.vault.get_item(a), Err(Error::ItemCorrupted(_))));
    }

    #[test]
    fn edited_revision_fails() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        sql(
            &f,
            &format!("UPDATE items SET revision = 99 WHERE id = '{a}'"),
        );
        assert!(matches!(f.vault.get_item(a), Err(Error::ItemCorrupted(_))));
    }

    #[test]
    fn swapped_vault_keys_fail() {
        let mut f = fixture();
        let second = add_vault(&mut f, "Second");
        let third = add_vault(&mut f, "Third");
        sql(
            &f,
            &format!(
                "CREATE TEMP TABLE t AS SELECT id, key_nonce, wrapped_key FROM vaults;
                 UPDATE vaults SET key_nonce = (SELECT key_nonce FROM t WHERE id = '{third}'),
                                   wrapped_key = (SELECT wrapped_key FROM t WHERE id = '{third}') WHERE id = '{second}';
                 UPDATE vaults SET key_nonce = (SELECT key_nonce FROM t WHERE id = '{second}'),
                                   wrapped_key = (SELECT wrapped_key FROM t WHERE id = '{second}') WHERE id = '{third}';"
            ),
        );
        assert!(matches!(reopen(&f), Err(Error::VaultCorrupted(_))));
    }

    #[test]
    fn tampered_vault_name_fails() {
        let f = fixture();
        sql(&f, "UPDATE vaults SET name_nonce = zeroblob(24)");
        assert!(matches!(reopen(&f), Err(Error::VaultCorrupted(_))));
    }

    #[test]
    fn update_bumps_revision_and_keeps_password_history() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "old")).unwrap();
        f.vault.update_item(a, &login("A", "new")).unwrap();
        let item = f.vault.get_item(a).unwrap();
        assert_eq!(item.revision, 2);
        let ItemData::Login(l) = &item.data else {
            panic!("not a login")
        };
        assert_eq!(l.password, "new");
        assert_eq!(l.password_history.len(), 1);
        assert_eq!(l.password_history[0].password, "old");

        f.vault.update_item(a, &item.data).unwrap();
        let again = f.vault.get_item(a).unwrap();
        let ItemData::Login(l) = &again.data else {
            panic!("not a login")
        };
        assert_eq!(
            l.password_history.len(),
            1,
            "unchanged password added history"
        );

        // An update built from scratch (empty history) must not erase what is stored.
        f.vault.update_item(a, &login("A", "newer")).unwrap();
        let latest = f.vault.get_item(a).unwrap();
        let ItemData::Login(l) = &latest.data else {
            panic!("not a login")
        };
        let history: Vec<&str> = l
            .password_history
            .iter()
            .map(|c| c.password.as_str())
            .collect();
        assert_eq!(history, ["old", "new"]);
    }

    #[test]
    fn update_keeps_fields_from_a_newer_version() {
        let mut f = fixture();
        let mut data = login("A", "pw");
        if let ItemData::Login(l) = &mut data {
            l.extra
                .insert("passkeys".into(), serde_json::json!(["fake"]));
        }
        let a = f.vault.add_item(f.vault_id, &data).unwrap();

        f.vault.update_item(a, &login("A", "pw2")).unwrap();
        let item = f.vault.get_item(a).unwrap();
        let ItemData::Login(l) = &item.data else {
            panic!("not a login")
        };
        assert_eq!(l.extra["passkeys"], serde_json::json!(["fake"]));
    }

    #[test]
    fn delete_leaves_a_tombstone() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        f.vault.delete_item(a).unwrap();

        assert!(matches!(f.vault.get_item(a), Err(Error::ItemNotFound(_))));
        let listing = f.vault.list_items().unwrap();
        assert!(listing.items.is_empty() && listing.unreadable.is_empty());
        assert!(matches!(
            f.vault.delete_item(a),
            Err(Error::ItemNotFound(_))
        ));
        let (deleted, revision, nonce, ct): (bool, i64, Option<Vec<u8>>, Option<Vec<u8>>) = f
            .vault
            .conn
            .query_row(
                "SELECT deleted, revision, nonce, ciphertext FROM items WHERE id = ?1",
                [a.to_string()],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert!(deleted);
        assert_eq!(revision, 2);
        assert!(nonce.is_none() && ct.is_none());
    }

    #[test]
    fn corrupted_item_can_still_be_deleted() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        sql(
            &f,
            &format!("UPDATE items SET nonce = zeroblob(24) WHERE id = '{a}'"),
        );
        f.vault.delete_item(a).unwrap();
        let listing = f.vault.list_items().unwrap();
        assert!(listing.items.is_empty() && listing.unreadable.is_empty());
    }

    #[test]
    fn change_password_rewraps_keys_only() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        let other = SecretKey::generate().unwrap();
        assert!(matches!(
            f.vault.change_password("new password", &other, TEST_KDF),
            Err(Error::WrongSecretKey)
        ));
        f.vault
            .change_password("new password", &f.secret_key, TEST_KDF)
            .unwrap();

        let locked = LockedVault::open(&f.path).unwrap();
        assert!(matches!(
            locked.unlock(PASSWORD, &f.secret_key, &TEST_KDF),
            Err(Error::WrongCredentials)
        ));
        let v = locked
            .unlock("new password", &f.secret_key, &TEST_KDF)
            .unwrap();
        assert_eq!(v.get_item(a).unwrap().data, login("A", "pw"));
    }

    #[test]
    fn weak_kdf_params_are_upgraded_on_unlock() {
        let f = fixture();
        let stronger = KdfParams {
            mem_kib: 16,
            iterations: 2,
            parallelism: 1,
        };
        let v = LockedVault::open(&f.path)
            .unwrap()
            .unlock(PASSWORD, &f.secret_key, &stronger)
            .unwrap();
        assert_eq!(read_meta(&v.conn).unwrap().params, stronger);
        drop(v);
        // Still unlocks with the same password after the re-wrap, and a weaker target never downgrades.
        let mut v = reopen(&f).unwrap();
        assert_eq!(read_meta(&v.conn).unwrap().params, stronger);
        v.change_password("new password", &f.secret_key, TEST_KDF)
            .unwrap();
        assert_eq!(read_meta(&v.conn).unwrap().params, stronger);
    }

    #[test]
    fn failed_create_leaves_no_file_behind() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let sk = SecretKey::generate().unwrap();
        let invalid = KdfParams {
            mem_kib: u32::MAX,
            ..TEST_KDF
        };
        assert!(matches!(
            LockedVault::create(&path, PASSWORD, &sk, invalid, "x"),
            Err(Error::UnsupportedFormat)
        ));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);

        LockedVault::create(&path, PASSWORD, &sk, TEST_KDF, "x").unwrap();
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn create_refuses_an_existing_file_and_open_rejects_non_vaults() {
        let f = fixture();
        assert!(matches!(
            LockedVault::create(&f.path, PASSWORD, &f.secret_key, TEST_KDF, "x"),
            Err(Error::AlreadyExists)
        ));
        let junk = f.path.with_file_name("junk.db");
        std::fs::write(&junk, b"not a database").unwrap();
        assert!(matches!(
            LockedVault::open(&junk),
            Err(Error::UnsupportedFormat)
        ));
        assert!(LockedVault::open(f.path.with_file_name("missing.db")).is_err());
    }

    #[test]
    fn a_backup_restores_with_its_items() {
        let mut f = fixture();
        let kept = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup.db");
        std::fs::write(&backup, b"an older backup").unwrap();

        locked(&f).backup_to(&backup).unwrap();
        let later = f.vault.add_item(f.vault_id, &login("B", "pw")).unwrap();

        let restored = dir.path().join("Sarout").join("vault.db");
        let vault = LockedVault::restore(&backup, &restored, Some(&f.secret_key))
            .unwrap()
            .unlock(PASSWORD, &f.secret_key, &TEST_KDF)
            .unwrap();
        assert_eq!(vault.get_item(kept).unwrap().data, login("A", "pw"));
        assert!(matches!(vault.get_item(later), Err(Error::ItemNotFound(_))));
        // Only the backup and the new folder: no temp files left.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_journal_left_by_a_crash_does_not_corrupt_a_restored_vault() {
        let mut f = fixture();
        let a = f.vault.add_item(f.vault_id, &login("A", "pw")).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup.db");
        locked(&f).backup_to(&backup).unwrap();

        // A hot journal, as a crash in the middle of a write leaves it: copied while a transaction
        // that has already spilled to the file is open.
        let path = dir.path().join("vault.db");
        sql(
            &f,
            "PRAGMA cache_size = 1; PRAGMA cache_spill = 1; BEGIN;
             CREATE TABLE filler (x BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 200)
             INSERT INTO filler SELECT randomblob(2000) FROM n;
             UPDATE items SET updated_at = 1; UPDATE meta SET created_at = 1;",
        );
        let journal = f.path.with_file_name("vault.db-journal");
        let stray = dir.path().join("vault.db-journal");
        std::fs::copy(journal, &stray).unwrap();
        assert!(std::fs::metadata(&stray).unwrap().len() > 512);
        sql(&f, "ROLLBACK");

        let vault = LockedVault::restore(&backup, &path, None)
            .unwrap()
            .unlock(PASSWORD, &f.secret_key, &TEST_KDF)
            .unwrap();
        assert_eq!(vault.get_item(a).unwrap().data, login("A", "pw"));
        assert!(!stray.exists());
        let kept = std::fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();
                name.to_string_lossy().starts_with("vault.db-journal.old-")
            })
            .count();
        assert_eq!(kept, 1);
    }

    #[test]
    fn a_backup_never_replaces_the_vault_itself() {
        let f = fixture();
        assert!(matches!(
            locked(&f).backup_to(&f.path),
            Err(Error::BackupOverVault)
        ));
        assert!(reopen(&f).is_ok());
    }

    #[test]
    fn restore_refuses_bad_files_other_keys_and_an_existing_vault() {
        let f = fixture();
        let dir = tempfile::tempdir().unwrap();
        let backup = dir.path().join("backup.db");
        locked(&f).backup_to(&backup).unwrap();
        let target = dir.path().join("new").join("vault.db");

        let other = SecretKey::generate().unwrap();
        assert!(matches!(
            LockedVault::restore(&backup, &target, Some(&other)),
            Err(Error::WrongSecretKey)
        ));
        let bytes = std::fs::read(&backup).unwrap();
        let bad = dir.path().join("bad.db");
        for content in [b"not a database".as_slice(), &bytes[..bytes.len() / 2]] {
            std::fs::write(&bad, content).unwrap();
            assert!(matches!(
                LockedVault::restore(&bad, &target, None),
                Err(Error::UnsupportedFormat)
            ));
        }
        assert!(!target.exists());
        assert_eq!(
            std::fs::read_dir(target.parent().unwrap()).unwrap().count(),
            0,
            "temp files left behind"
        );

        assert!(matches!(
            LockedVault::restore(&backup, &f.path, None),
            Err(Error::AlreadyExists)
        ));
    }

    #[test]
    fn secrets_never_appear_in_debug_output_or_the_file() {
        let mut f = fixture();
        let id = f
            .vault
            .add_item(f.vault_id, &login(SENTINEL, SENTINEL))
            .unwrap();
        let item = f.vault.get_item(id).unwrap();
        let debug = format!(
            "{:?} {:?} {:?} {:?} {:?} {:?}",
            f.vault,
            item,
            item.data,
            f.vault.list_items().unwrap(),
            f.secret_key,
            Error::ItemCorrupted(id),
        );
        assert!(!debug.contains(SENTINEL), "sentinel leaked: {debug}");
        let key_hex: String = f
            .secret_key
            .expose()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert!(!debug.contains(&key_hex));

        drop(f.vault);
        let file = std::fs::read(&f.path).unwrap();
        assert!(
            !file
                .windows(SENTINEL.len())
                .any(|w| w == SENTINEL.as_bytes()),
            "sentinel stored in plaintext"
        );
    }
}
