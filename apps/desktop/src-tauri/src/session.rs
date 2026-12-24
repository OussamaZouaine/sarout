use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use sarout_core::{
    DpapiKeyStore, Error, Generated, ItemData, KdfParams, KeyState, LockedVault, SecretKey,
    SecretKeyStore, UnlockedVault, check_master_password, create_account,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

use crate::import::Staged;

#[derive(Default)]
struct State {
    // Dropping the vault zeroizes its keys.
    vault: Option<UnlockedVault>,
    // Bumped by every lock, so an unlock or create whose KDF was running at the time can't store
    // its vault afterwards (Win+L during the ~0.5 s KDF would otherwise leave it unlocked).
    epoch: u64,
    opening: u32,
    // Holds passwords in the clear, so it goes when the vault does.
    staged: Option<Staged>,
    // The Secret Key waiting for the emergency kit's save dialog. Goes with the vault too.
    held_key: Option<SecretKey>,
    // Bumped by a new import, Cancel and every lock, so a file picked or read before then (a dialog
    // left open across a lock) can't be staged.
    import: u64,
}

#[derive(Default)]
pub struct Session(Mutex<State>);

/// An unlock or create in progress. Dropping it without `finish` (an error or a panic) just ends it.
pub struct Opening<'a> {
    session: &'a Session,
    epoch: u64,
}

impl Session {
    fn state(&self) -> MutexGuard<'_, State> {
        // A panic while the lock was held must not keep the vault unlocked: take the lock over.
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn begin_open(&self) -> Opening<'_> {
        let mut state = self.state();
        state.opening += 1;
        Opening {
            session: self,
            epoch: state.epoch,
        }
    }

    /// True if this changed anything: it dropped the vault or voided an unlock or create in
    /// progress (the UI must then leave whatever screen that unlock was going to replace).
    pub fn lock(&self) -> bool {
        let mut state = self.state();
        state.epoch += 1;
        state.staged = None;
        state.held_key = None;
        state.import += 1;
        state.vault.take().is_some() || state.opening > 0
    }

    pub fn is_unlocked(&self) -> bool {
        self.state().vault.is_some()
    }

    fn unlocked_epoch(&self) -> Result<u64, &'static str> {
        let state = self.state();
        state.vault.as_ref().ok_or("the vault is locked")?;
        Ok(state.epoch)
    }

    /// Runs `f` under the session lock, unless a lock came in since `epoch`: a lock takes the
    /// window away, and the user would never learn what was changed.
    fn if_unlocked_since<R>(&self, epoch: u64, f: impl FnOnce() -> R) -> Result<R, &'static str> {
        let state = self.state();
        if state.epoch != epoch || state.vault.is_none() {
            return Err("the vault was locked, so nothing was changed");
        }
        Ok(f())
    }

    /// Keeps `key` until `take_key`, unless a lock came in since `epoch`.
    fn hold_key(&self, epoch: u64, key: SecretKey) -> Result<(), &'static str> {
        let mut state = self.state();
        if state.epoch != epoch || state.vault.is_none() {
            return Err("the vault was locked");
        }
        state.held_key = Some(key);
        Ok(())
    }

    /// `None` once a lock has dropped it.
    pub fn take_key(&self) -> Option<SecretKey> {
        self.state().held_key.take()
    }

    /// A token for `stage`, taken before the file dialog opens. Refused while locked.
    pub fn begin_import(&self) -> Result<u64, String> {
        let mut state = self.state();
        state.vault.as_ref().ok_or("the vault is locked")?;
        state.import += 1;
        Ok(state.import)
    }

    /// Keeps a read import file until it is confirmed, unless `token` is out of date.
    pub fn stage(&self, token: u64, staged: Staged) -> Result<(), String> {
        let mut state = self.state();
        if state.import != token {
            return Err("the import was cancelled".into());
        }
        state.staged = Some(staged);
        Ok(())
    }

    /// The staged file and the token that puts it back.
    pub fn take_staged(&self) -> Option<(u64, Staged)> {
        let mut state = self.state();
        let staged = state.staged.take()?;
        Some((state.import, staged))
    }

    pub fn cancel_import(&self) {
        let mut state = self.state();
        state.staged = None;
        state.import += 1;
    }

    pub fn with<R, E: ToString>(
        &self,
        f: impl FnOnce(&mut UnlockedVault) -> Result<R, E>,
    ) -> Result<R, String> {
        let mut state = self.state();
        let vault = state.vault.as_mut().ok_or("the vault is locked")?;
        f(vault).map_err(|e| e.to_string())
    }
}

impl Opening<'_> {
    /// Stores the vault unless a lock came in since `begin_open`; then the vault is dropped.
    pub fn finish(self, vault: UnlockedVault) -> Result<(), String> {
        self.finish_after(vault, || Ok(()))
    }

    /// `before` writes to disk under the session lock, so a lock either voids it or waits for it.
    fn finish_after(
        self,
        vault: UnlockedVault,
        before: impl FnOnce() -> Result<(), Error>,
    ) -> Result<(), String> {
        let mut state = self.session.state();
        if state.epoch != self.epoch {
            return Err("the vault was locked while it was opening".into());
        }
        before().map_err(|e| e.to_string())?;
        state.vault = Some(vault);
        Ok(())
    }
}

impl Drop for Opening<'_> {
    fn drop(&mut self) {
        self.session.state().opening -= 1;
    }
}

/// What the item list shows. Never carries a password, note body or TOTP secret.
#[derive(Serialize)]
pub struct ItemSummary {
    pub id: String,
    pub kind: &'static str,
    pub title: String,
    pub subtitle: String,
    pub has_password: bool,
    /// Unix milliseconds of the last save.
    pub updated_at: i64,
}

pub fn summaries(vault: &UnlockedVault) -> Result<Vec<ItemSummary>, Error> {
    let listing = vault.list_items()?;
    let mut list: Vec<_> = listing
        .items
        .into_iter()
        .map(|item| {
            let (kind, subtitle, has_password) = match &item.data {
                ItemData::Login(l) => ("login", l.username.clone(), !l.password.is_empty()),
                ItemData::Note(_) => ("note", String::new(), false),
                ItemData::Generated(g) => ("generated", String::new(), !g.password.is_empty()),
            };
            ItemSummary {
                id: item.id.to_string(),
                kind,
                title: item.data.title().to_owned(),
                subtitle,
                has_password,
                updated_at: item.updated_at,
            }
        })
        .chain(listing.unreadable.into_iter().map(|item| ItemSummary {
            id: item.id,
            kind: "unreadable",
            title: String::new(),
            subtitle: String::new(),
            has_password: false,
            updated_at: item.updated_at.unwrap_or(0),
        }))
        .collect();
    list.sort_by_cached_key(|s| s.title.to_lowercase());
    Ok(list)
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Username,
    Password,
}

/// Read here, not in the UI, so the item list can copy a password it never holds.
pub fn field(vault: &UnlockedVault, id: Uuid, field: Field) -> Result<Zeroizing<String>, String> {
    let item = vault.get_item(id).map_err(|e| e.to_string())?;
    Ok(Zeroizing::new(match (&item.data, field) {
        (ItemData::Login(login), Field::Username) => login.username.clone(),
        (ItemData::Login(login), Field::Password) => login.password.clone(),
        (ItemData::Generated(generated), Field::Password) => generated.password.clone(),
        _ => return Err("this item has no such field".into()),
    }))
}

// The generator history (docs/PROTOCOL.md).
const MAX_GENERATED: usize = 50;

/// Stores a generated password, and drops the ones past the newest [`MAX_GENERATED`].
pub fn remember_generated(vault: &mut UnlockedVault, generated: Generated) -> Result<(), String> {
    save(vault, None, ItemData::Generated(generated))?;
    let listing = vault.list_items().map_err(|e| e.to_string())?;
    // Listed oldest first.
    let old: Vec<Uuid> = listing
        .items
        .iter()
        .filter(|item| matches!(item.data, ItemData::Generated(_)))
        .map(|item| item.id)
        .collect();
    for id in &old[..old.len().saturating_sub(MAX_GENERATED)] {
        vault.delete_item(*id).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Adds the item to the first vault when `id` is `None`, else updates it. The UI never sets
/// `created_at`: it is stamped here on add and kept by the UI's round trip on update.
pub fn save(
    vault: &mut UnlockedVault,
    id: Option<Uuid>,
    mut data: ItemData,
) -> Result<Uuid, String> {
    match id {
        Some(id) => {
            // update_item keeps history and unknown fields only when the type is unchanged, so a
            // type switch would silently drop them.
            let stored = vault.get_item(id).map_err(|e| e.to_string())?;
            if std::mem::discriminant(&stored.data) != std::mem::discriminant(&data) {
                return Err("an item can't change type".into());
            }
            vault.update_item(id, &data).map_err(|e| e.to_string())?;
            Ok(id)
        }
        None => {
            let created = now_ms();
            match &mut data {
                ItemData::Login(l) => l.created_at = created,
                ItemData::Note(n) => n.created_at = created,
                ItemData::Generated(g) => g.created_at = created,
            }
            let (vault_id, _) = vault
                .vaults()
                .map_err(|e| e.to_string())?
                .into_iter()
                .next()
                .ok_or("this file holds no vault")?;
            vault.add_item(vault_id, &data).map_err(|e| e.to_string())
        }
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

// While this file exists the user hasn't confirmed saving the emergency kit (a crash or a closed
// window during onboarding); unlocking shows the kit again until they do.
fn kit_pending_marker(vault: &Path) -> PathBuf {
    vault.with_file_name("kit-pending")
}

pub fn create(
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(UnlockedVault, Zeroizing<String>), Error> {
    // Checked before the marker is written, so a refused password leaves nothing behind.
    check_master_password(password)?;
    // The marker goes before the vault so no crash can leave a vault without it; the exists check
    // keeps an existing, already confirmed vault from getting one.
    if path.exists() {
        return Err(Error::AlreadyExists);
    }
    let marker = kit_pending_marker(path);
    if let Some(dir) = marker.parent() {
        std::fs::create_dir_all(dir)?;
    }
    std::fs::write(&marker, b"")?;
    // A key whose Hello is gone opens nothing and would block the new vault.
    if matches!(key_store.state(), Ok(KeyState::Hello { available: false })) {
        key_store.set_aside_unreadable()?;
    }
    match create_account(path, password, key_store, kdf) {
        Ok((vault, secret_key)) => Ok((vault, secret_key.to_kit_string())),
        Err(e) => {
            // No vault came of it, so no kit is pending; a stray marker would show a kit at the
            // first unlock of a vault made later (say by `sarout init`) whose kit was confirmed.
            let _ = std::fs::remove_file(&marker);
            Err(e)
        }
    }
}

pub fn unlock(
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(UnlockedVault, Option<Zeroizing<String>>), Error> {
    let locked = LockedVault::open(path)?;
    let secret_key = key_store.load()?.ok_or(Error::MissingSecretKey)?;
    let vault = locked.unlock(password, &secret_key, &kdf)?;
    // Only after a successful unlock: the kit must never be shown to someone who can't open the vault.
    let kit = kit_pending_marker(path)
        .exists()
        .then(|| secret_key.to_kit_string());
    Ok((vault, kit))
}

/// `field` names the input at fault, if one is.
#[derive(Debug, Serialize)]
pub struct ChangeError {
    pub field: Option<&'static str>,
    pub message: String,
}

impl<E: ToString> From<E> for ChangeError {
    fn from(e: E) -> Self {
        Self {
            field: None,
            message: e.to_string(),
        }
    }
}

/// Re-wraps the vault keys under `new`. Works on its own connection, so the session is not held for
/// the two KDF runs; its vault keys stay valid because only their wrapping changes.
pub fn change_password(
    session: &Session,
    path: &Path,
    current: &str,
    new: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(), ChangeError> {
    let epoch = session.unlocked_epoch()?;
    check_master_password(new).map_err(|e| ChangeError {
        field: Some("new"),
        message: e.to_string(),
    })?;
    let secret_key = key_store.load()?.ok_or(Error::MissingSecretKey)?;
    // Asked for even though the vault is open: someone at an unattended PC must not be able to
    // lock the owner out.
    let mut vault = LockedVault::open(path)?
        .unlock(current, &secret_key, &kdf)
        .map_err(|e| match e {
            Error::WrongCredentials => ChangeError {
                field: Some("current"),
                message: "the current master password is wrong".into(),
            },
            e => e.into(),
        })?;
    let prepared = vault.prepare_password(new, &secret_key, kdf)?;
    // A lock takes the window away, and the user would never learn that the password changed. So a
    // lock before this point cancels the change; one after it waits for the write.
    let state = session.state();
    if state.epoch != epoch {
        return Err("the vault was locked, so the master password was not changed".into());
    }
    vault.apply_password(prepared)?;
    Ok(())
}

pub fn restore(backup: &Path, path: &Path, key_store: &dyn SecretKeyStore) -> Result<(), String> {
    let stored = match key_store.load() {
        Ok(key) => key,
        // Recovery asks for the key and moves the file away.
        Err(Error::UnreadableSecretKey | Error::HelloUnavailable) => None,
        Err(e) => return Err(e.to_string()),
    };
    match LockedVault::restore(backup, path, stored.as_ref()) {
        Ok(_) => Ok(()),
        // Installing it would lock the user out: the app only asks for a key when none is stored.
        Err(Error::WrongSecretKey) => Err(
            "this backup needs a different Secret Key than the one on this PC. \
             To use it, move secret.key out of %APPDATA%\\Sarout, then restore again."
                .into(),
        ),
        Err(e) => Err(e.to_string()),
    }
}

pub fn set_hello(
    session: &Session,
    path: &Path,
    password: &str,
    on: bool,
    key_store: &DpapiKeyStore,
    kdf: KdfParams,
) -> Result<(), ChangeError> {
    let epoch = session.unlocked_epoch()?;
    let secret_key = verified_key(session, path, password, key_store, kdf)?;
    // Prompts, so it runs outside the session lock.
    if let Some(change) = key_store.prepare_hello(&secret_key, on)? {
        session.if_unlocked_since(epoch, || change.commit())??;
    }
    Ok(())
}

/// The Secret Key, once `password` has been shown to open the vault with it. For changes to how the
/// key is stored, which someone at an unattended PC must not be able to make.
pub fn verified_key(
    session: &Session,
    path: &Path,
    password: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<SecretKey, ChangeError> {
    session.unlocked_epoch()?;
    let secret_key = key_store.load()?.ok_or(Error::MissingSecretKey)?;
    LockedVault::open(path)?
        .unlock(password, &secret_key, &kdf)
        .map_err(|e| match e {
            Error::WrongCredentials => ChangeError {
                field: Some("current"),
                message: "the current master password is wrong".into(),
            },
            e => e.into(),
        })?;
    Ok(secret_key)
}

/// Holds the Secret Key in the session while the save dialog is open, so a lock wipes it.
/// Without `password` only the kit screen's unconfirmed kit can be saved.
pub fn hold_kit_key(
    session: &Session,
    path: &Path,
    password: Option<&str>,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(), ChangeError> {
    let epoch = session.unlocked_epoch()?;
    let key = match password {
        Some(password) => verified_key(session, path, password, key_store, kdf)?,
        None => pending_kit_key(session, path, key_store)?,
    };
    Ok(session.hold_key(epoch, key)?)
}

/// Writes beside `dest` and moves into place, so a full or unplugged drive leaves a kit that was
/// already there untouched.
pub fn write_kit(dest: &Path, content: &[u8]) -> io::Result<()> {
    let dir = dest
        .parent()
        .filter(|dir| !dir.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(content)?;
    file.as_file().sync_all()?;
    file.persist(dest)?;
    Ok(())
}

/// The Secret Key for the kit screen, which already shows it: only while that kit is unconfirmed.
/// Afterwards `verified_key` is the way to it.
pub fn pending_kit_key(
    session: &Session,
    path: &Path,
    key_store: &dyn SecretKeyStore,
) -> Result<SecretKey, ChangeError> {
    session.unlocked_epoch()?;
    if !kit_pending_marker(path).exists() {
        return Err("enter your master password to save the kit again".into());
    }
    Ok(key_store.load()?.ok_or(Error::MissingSecretKey)?)
}

/// True when only the emergency kit can open the vault. Never prompts.
pub fn needs_secret_key(key_store: &dyn SecretKeyStore) -> bool {
    matches!(
        key_store.state(),
        Ok(KeyState::Missing | KeyState::Unreadable | KeyState::Hello { available: false })
    )
}

pub fn recover(
    opening: Opening<'_>,
    path: &Path,
    password: &str,
    kit: &str,
    key_store: &dyn SecretKeyStore,
    kdf: KdfParams,
) -> Result<(), String> {
    // A key behind Windows Hello may be replaced too: the way back in if Hello stops working.
    let replace = match key_store.state().map_err(|e| e.to_string())? {
        KeyState::Missing => false,
        KeyState::Unreadable | KeyState::Hello { .. } => true,
        KeyState::Stored => return Err("a Secret Key is already stored".into()),
    };
    let secret_key = SecretKey::parse(kit).map_err(|e| e.to_string())?;
    let vault = LockedVault::open(path)
        .and_then(|locked| locked.unlock(password, &secret_key, &kdf))
        .map_err(|e| e.to_string())?;
    opening.finish_after(vault, || {
        if replace {
            key_store.set_aside_unreadable()?;
        }
        key_store.save(&secret_key)
    })?;
    // Typing the key shows the kit is saved. Best effort: a leftover marker only shows the kit again.
    let _ = confirm_kit_saved(path);
    Ok(())
}

pub fn confirm_kit_saved(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(kit_pending_marker(path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use sarout_core::MemoryKeyStore;

    use super::*;

    // Real Argon2 parameters take minutes in a debug build.
    const FAST_KDF: KdfParams = KdfParams {
        mem_kib: 8,
        iterations: 1,
        parallelism: 1,
    };
    const PASSWORD: &str = "correct horse battery";

    #[test]
    fn create_leaves_the_marker_until_the_kit_is_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");

        create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        assert!(kit_pending_marker(&path).exists());

        confirm_kit_saved(&path).unwrap();
        assert!(!kit_pending_marker(&path).exists());
        confirm_kit_saved(&path).unwrap();
    }

    #[test]
    fn unlock_returns_the_kit_only_while_it_is_unconfirmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let (_, kit) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();

        let (_, shown) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert_eq!(shown.as_deref(), Some(&*kit));

        confirm_kit_saved(&path).unwrap();
        let (_, shown) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(shown.is_none());
    }

    #[test]
    fn a_wrong_password_unlocks_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        create(&path, PASSWORD, &keys, FAST_KDF).unwrap();

        let err = unlock(&path, "wrong horse battery", &keys, FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::WrongCredentials));
    }

    struct BrokenKeyStore;

    impl SecretKeyStore for BrokenKeyStore {
        fn load(&self) -> Result<Option<sarout_core::SecretKey>, Error> {
            Ok(None)
        }
        fn save(&self, _: &sarout_core::SecretKey) -> Result<(), Error> {
            Err(Error::KeyStore("broken".into()))
        }
    }

    #[test]
    fn a_failed_create_leaves_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");

        let err = create(&path, PASSWORD, &BrokenKeyStore, FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::KeyStore(_)));
        assert!(!kit_pending_marker(&path).exists());
        assert!(!path.exists());
    }

    #[test]
    fn saved_items_list_without_secrets_and_update_in_place() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let (mut vault, _) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();

        let mut login = sarout_core::Login::default();
        login.title = "Zeta".into();
        login.username = "ann".into();
        login.password = "sentinel-pw".into();
        let id = save(&mut vault, None, ItemData::Login(login)).unwrap();
        let mut note = sarout_core::Note::default();
        note.title = "alpha".into();
        save(&mut vault, None, ItemData::Note(note)).unwrap();

        let list = summaries(&vault).unwrap();
        let titles: Vec<_> = list.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["alpha", "Zeta"]);
        assert_eq!(list[1].subtitle, "ann");
        assert!(list[1].has_password && !list[0].has_password);
        assert!(list.iter().all(|s| s.updated_at > 0));
        assert!(
            !serde_json::to_string(&list)
                .unwrap()
                .contains("sentinel-pw")
        );

        let item = vault.get_item(id).unwrap();
        assert!(matches!(&item.data, ItemData::Login(l) if l.created_at > 0));
        let mut edited = item.data.clone();
        let ItemData::Login(login) = &mut edited else {
            unreachable!()
        };
        login.title = "Zeta 2".into();
        assert_eq!(save(&mut vault, Some(id), edited).unwrap(), id);
        assert_eq!(vault.get_item(id).unwrap().data.title(), "Zeta 2");
        assert_eq!(summaries(&vault).unwrap().len(), 2);

        let as_note = ItemData::Note(sarout_core::Note::default());
        assert!(save(&mut vault, Some(id), as_note).is_err());
        assert_eq!(vault.get_item(id).unwrap().data.title(), "Zeta 2");
    }

    #[test]
    fn field_reads_a_login_and_refuses_a_note() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let (mut vault, _) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        let mut login = sarout_core::Login::default();
        login.username = "ann".into();
        login.password = "sentinel-pw".into();
        let login = save(&mut vault, None, ItemData::Login(login)).unwrap();
        let note = save(
            &mut vault,
            None,
            ItemData::Note(sarout_core::Note::default()),
        )
        .unwrap();

        assert_eq!(*field(&vault, login, Field::Username).unwrap(), "ann");
        assert_eq!(
            *field(&vault, login, Field::Password).unwrap(),
            "sentinel-pw"
        );
        assert!(field(&vault, note, Field::Password).is_err());
    }

    #[test]
    fn lock_reports_only_an_actual_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        let session = Session::default();
        session.begin_open().finish(vault).unwrap();

        assert!(session.lock());
        assert!(!session.is_unlocked());
        assert!(!session.lock());

        // A lock while the KDF runs voids that unlock and still counts as a lock.
        let opening = session.begin_open();
        let (vault, _) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(session.lock());
        assert!(opening.finish(vault).is_err());
        assert!(!session.is_unlocked());
        assert!(
            !session.lock(),
            "a voided unlock must not count as still opening"
        );

        // A failed unlock (opening dropped unfinished) leaves nothing behind either.
        drop(session.begin_open());
        assert!(!session.lock());
    }

    #[test]
    fn recover_stores_the_key_only_after_a_successful_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let (_, kit) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        let keys = MemoryKeyStore::default();
        assert!(needs_secret_key(&keys));

        let other = SecretKey::generate().unwrap().to_kit_string();
        let cases = [
            (PASSWORD, "SR1-NOPE", Error::InvalidSecretKey),
            (PASSWORD, other.as_str(), Error::WrongSecretKey),
            ("wrong horse battery", kit.as_str(), Error::WrongCredentials),
        ];
        let session = Session::default();
        let try_recover = |password: &str, typed: &str| {
            recover(
                session.begin_open(),
                &path,
                password,
                typed,
                &keys,
                FAST_KDF,
            )
        };
        for (password, typed, expected) in cases {
            let err = try_recover(password, typed).unwrap_err();
            assert_eq!(err, expected.to_string());
            assert!(keys.load().unwrap().is_none());
            assert!(kit_pending_marker(&path).exists());
        }

        // A lock while the KDF runs: the unlock is void and nothing is stored.
        let opening = session.begin_open();
        session.lock();
        assert!(recover(opening, &path, PASSWORD, &kit, &keys, FAST_KDF).is_err());
        assert!(keys.load().unwrap().is_none());

        try_recover(PASSWORD, &kit.to_lowercase()).unwrap();

        assert!(session.is_unlocked());
        assert!(!needs_secret_key(&keys));
        assert!(!kit_pending_marker(&path).exists());
        let (_, shown) = unlock(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(shown.is_none());
        assert!(try_recover(PASSWORD, &kit).is_err());
    }

    /// Holds a key file this account can't read until it is set aside.
    #[derive(Default)]
    struct UnreadableKeyStore {
        moved: std::cell::Cell<bool>,
        keys: MemoryKeyStore,
    }

    impl SecretKeyStore for UnreadableKeyStore {
        fn load(&self) -> Result<Option<SecretKey>, Error> {
            if self.moved.get() {
                self.keys.load()
            } else {
                Err(Error::UnreadableSecretKey)
            }
        }
        fn save(&self, key: &SecretKey) -> Result<(), Error> {
            assert!(self.moved.get(), "saved over the unreadable key");
            self.keys.save(key)
        }
        fn set_aside_unreadable(&self) -> Result<(), Error> {
            self.moved.set(true);
            Ok(())
        }
    }

    #[test]
    fn recover_moves_an_unreadable_key_only_after_a_successful_unlock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let (_, kit) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        let keys = UnreadableKeyStore::default();
        assert!(needs_secret_key(&keys));

        let session = Session::default();
        let try_recover =
            |password: &str| recover(session.begin_open(), &path, password, &kit, &keys, FAST_KDF);
        assert!(try_recover("wrong horse battery").is_err());
        assert!(!keys.moved.get());

        try_recover(PASSWORD).unwrap();
        assert!(!needs_secret_key(&keys));
    }

    /// A key behind a Windows Hello that still works; setting it aside takes Hello off.
    #[derive(Default)]
    struct HelloKeyStore(UnreadableKeyStore);

    impl SecretKeyStore for HelloKeyStore {
        fn state(&self) -> Result<KeyState, Error> {
            Ok(if self.0.moved.get() {
                KeyState::Stored
            } else {
                KeyState::Hello { available: true }
            })
        }
        fn load(&self) -> Result<Option<SecretKey>, Error> {
            Err(Error::HelloCancelled)
        }
        fn save(&self, key: &SecretKey) -> Result<(), Error> {
            self.0.save(key)
        }
        fn set_aside_unreadable(&self) -> Result<(), Error> {
            self.0.set_aside_unreadable()
        }
    }

    #[test]
    fn the_emergency_kit_gets_past_windows_hello_only_with_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let (_, kit) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        let keys = HelloKeyStore::default();
        // Hello works, so the app opens on the unlock screen, not on recovery.
        assert!(!needs_secret_key(&keys));

        let session = Session::default();
        let try_recover =
            |password: &str| recover(session.begin_open(), &path, password, &kit, &keys, FAST_KDF);
        assert!(try_recover("wrong horse battery").is_err());
        assert!(!keys.0.moved.get());
        try_recover(PASSWORD).unwrap();
        assert!(keys.0.moved.get());
    }

    /// A key whose Windows Hello credential is gone.
    #[derive(Default)]
    struct GoneHelloKeyStore(UnreadableKeyStore);

    impl SecretKeyStore for GoneHelloKeyStore {
        fn state(&self) -> Result<KeyState, Error> {
            Ok(if self.0.moved.get() {
                KeyState::Missing
            } else {
                KeyState::Hello { available: false }
            })
        }
        fn load(&self) -> Result<Option<SecretKey>, Error> {
            if self.0.moved.get() {
                self.0.keys.load()
            } else {
                Err(Error::HelloUnavailable)
            }
        }
        fn save(&self, key: &SecretKey) -> Result<(), Error> {
            self.0.save(key)
        }
        fn set_aside_unreadable(&self) -> Result<(), Error> {
            self.0.set_aside_unreadable()
        }
    }

    #[test]
    fn a_lost_hello_key_blocks_neither_restoring_nor_creating_a_vault() {
        let dir = tempfile::tempdir().unwrap();
        let (vault, backup) = (dir.path().join("vault.db"), dir.path().join("backup.db"));
        create(&vault, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        LockedVault::open(&vault)
            .unwrap()
            .backup_to(&backup)
            .unwrap();

        let keys = GoneHelloKeyStore::default();
        restore(&backup, &dir.path().join("restored.db"), &keys).unwrap();
        create(&dir.path().join("new.db"), PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(keys.0.moved.get());
    }

    #[test]
    fn a_change_is_dropped_when_a_lock_came_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let session = Session::default();
        let (vault, _) = create(&path, PASSWORD, &MemoryKeyStore::default(), FAST_KDF).unwrap();
        session.begin_open().finish(vault).unwrap();
        let epoch = session.unlocked_epoch().unwrap();
        assert!(session.if_unlocked_since(epoch, || ()).is_ok());
        session.lock();
        assert!(session.if_unlocked_since(epoch, || ()).is_err());
    }

    #[test]
    fn a_lock_drops_the_key_held_for_the_save_dialog() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let session = Session::default();
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        session.begin_open().finish(vault).unwrap();
        let hold = || hold_kit_key(&session, &path, Some(PASSWORD), &keys, FAST_KDF);
        hold().unwrap();
        assert!(session.take_key().is_some());
        hold().unwrap();
        session.lock();
        assert!(session.take_key().is_none());

        let dest = dir.path().join("kit.pdf");
        write_kit(&dest, b"first").unwrap();
        write_kit(&dest, b"second").unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), b"second");
    }

    #[test]
    fn the_kit_needs_no_password_only_until_it_is_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let session = Session::default();
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(pending_kit_key(&session, &path, &keys).is_err(), "locked");
        session.begin_open().finish(vault).unwrap();
        assert!(pending_kit_key(&session, &path, &keys).is_ok());
        confirm_kit_saved(&path).unwrap();
        assert!(pending_kit_key(&session, &path, &keys).is_err());
    }

    #[test]
    fn a_key_is_handed_out_for_hello_changes_only_with_the_password() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let session = Session::default();
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        let ask = |password: &str| verified_key(&session, &path, password, &keys, FAST_KDF);
        assert!(ask(PASSWORD).is_err(), "handed out while locked");
        session.begin_open().finish(vault).unwrap();
        assert_eq!(
            ask("wrong horse battery").unwrap_err().field,
            Some("current")
        );
        assert!(ask(PASSWORD).is_ok());
    }

    #[test]
    fn change_password_needs_the_current_one_and_keeps_the_session_working() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let session = Session::default();
        let new = "a different passphrase";
        let change = |current: &str, new: &str| {
            change_password(&session, &path, current, new, &keys, FAST_KDF)
        };
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        assert!(change(PASSWORD, new).is_err(), "changed while locked");
        session.begin_open().finish(vault).unwrap();

        let wrong = change("wrong horse battery", new).unwrap_err();
        assert_eq!(wrong.field, Some("current"));
        assert_eq!(change(PASSWORD, "short").unwrap_err().field, Some("new"));
        assert!(unlock(&path, PASSWORD, &keys, FAST_KDF).is_ok());

        change(PASSWORD, new).unwrap();

        assert!(unlock(&path, PASSWORD, &keys, FAST_KDF).is_err());
        let mut note = sarout_core::Note::default();
        note.title = "saved after the change".into();
        let id = session
            .with(|v| save(v, None, ItemData::Note(note)))
            .unwrap();
        let (reopened, _) = unlock(&path, new, &keys, FAST_KDF).unwrap();
        assert_eq!(
            reopened.get_item(id).unwrap().data.title(),
            "saved after the change"
        );
    }

    /// Locks the session when the key is read, which is after the change has started.
    struct LockingKeyStore<'a>(&'a MemoryKeyStore, &'a Session);

    impl SecretKeyStore for LockingKeyStore<'_> {
        fn load(&self) -> Result<Option<SecretKey>, Error> {
            self.1.lock();
            self.0.load()
        }
        fn save(&self, _: &SecretKey) -> Result<(), Error> {
            unreachable!()
        }
    }

    #[test]
    fn a_lock_during_a_password_change_cancels_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let (vault, _) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        let session = Session::default();
        session.begin_open().finish(vault).unwrap();

        let locking = LockingKeyStore(&keys, &session);
        let new = "a different passphrase";
        assert!(change_password(&session, &path, PASSWORD, new, &locking, FAST_KDF).is_err());

        assert!(unlock(&path, PASSWORD, &keys, FAST_KDF).is_ok());
    }

    #[test]
    fn restore_on_a_new_device_leads_to_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vault.db");
        let keys = MemoryKeyStore::default();
        let (_, kit) = create(&path, PASSWORD, &keys, FAST_KDF).unwrap();
        let backup = dir.path().join("backup.db");
        LockedVault::open(&path)
            .and_then(|vault| vault.backup_to(&backup))
            .unwrap();

        let restored = dir.path().join("new").join("vault.db");
        let other = MemoryKeyStore::default();
        other.save(&SecretKey::generate().unwrap()).unwrap();
        let err = restore(&backup, &restored, &other).unwrap_err();
        assert!(err.contains("secret.key"));
        assert!(!restored.exists());

        let empty = MemoryKeyStore::default();
        restore(&backup, &restored, &empty).unwrap();
        assert!(needs_secret_key(&empty));
        let session = Session::default();
        recover(
            session.begin_open(),
            &restored,
            PASSWORD,
            &kit,
            &empty,
            FAST_KDF,
        )
        .unwrap();
        assert!(session.is_unlocked());
    }

    #[test]
    fn a_refused_password_leaves_no_marker() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Sarout").join("vault.db");

        let err = create(&path, "short", &MemoryKeyStore::default(), FAST_KDF).unwrap_err();

        assert!(matches!(err, Error::WeakPassword));
        assert!(!kit_pending_marker(&path).exists());
        assert!(!path.exists());
    }
}
