#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autolock;
mod clipboard;
mod dialog;
mod import;
#[cfg(windows)]
mod ipc;
mod kit_pdf;
mod session;
mod tray;
mod window;
#[allow(unsafe_code)]
mod wipe;

use std::sync::atomic::Ordering;

use autolock::{LastLock, TypedKey};
use clipboard::Clipboard;
use sarout_core::{
    DpapiKeyStore, GeneratorOptions, ItemData, KdfParams, KeyState, LockedVault, SecretKeyStore,
    UnlockedVault, default_vault_path, generate,
};
use session::Session;
use tauri::{AppHandle, Manager, RunEvent, State, WebviewWindow, WindowEvent};
use uuid::Uuid;
use zeroize::Zeroizing;

#[tauri::command]
fn vault_exists() -> bool {
    // exists(), not is_file(): create_account refuses any existing path, so onboarding couldn't succeed.
    default_vault_path().is_some_and(|p| p.exists())
}

// Returns only the emergency kit string: the UI must never get the vault key or the KEK.
// Async + spawn_blocking: a sync command runs on the main thread, and Argon2 would freeze the window.
// Zeroizing and `wipe` cover Rust's copies of the password; WebView2's own buffers keep theirs.
#[tauri::command]
async fn create_vault(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<Zeroizing<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let opening = session.begin_open();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let (vault, kit) = session::create(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        opening.finish(vault)?;
        tray::refresh(&app);
        Ok(kit)
    })
    .await
    .map_err(|e| format!("creating the vault failed: {e}"))?
}

#[tauri::command]
async fn unlock(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<Option<Zeroizing<String>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let opening = session.begin_open();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let (vault, kit) = session::unlock(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        opening.finish(vault)?;
        tray::refresh(&app);
        Ok(kit)
    })
    .await
    .map_err(|e| format!("unlocking the vault failed: {e}"))?
}

// Async, like every command that asks Windows Hello something: waiting for it on the main thread
// can deadlock.
#[tauri::command]
async fn needs_secret_key() -> bool {
    tauri::async_runtime::spawn_blocking(|| {
        DpapiKeyStore::default_location().is_ok_and(|keys| session::needs_secret_key(&keys))
    })
    .await
    .unwrap_or(false)
}

#[derive(serde::Serialize)]
struct HelloStatus {
    on: bool,
    supported: bool,
}

#[tauri::command]
async fn hello_status() -> Result<HelloStatus, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let keys = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let state = keys.state().map_err(|e| e.to_string())?;
        Ok(HelloStatus {
            on: matches!(state, KeyState::Hello { .. }),
            supported: DpapiKeyStore::hello_supported(),
        })
    })
    .await
    .map_err(|e| format!("checking Windows Hello failed: {e}"))?
}

#[tauri::command]
async fn set_hello(
    app: AppHandle,
    current: Zeroizing<String>,
    on: bool,
) -> Result<(), session::ChangeError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location()?;
        session::set_hello(
            &session,
            &path,
            &current,
            on,
            &key_store,
            KdfParams::DEFAULT,
        )
    })
    .await
    .map_err(|e| format!("changing Windows Hello failed: {e}"))?
}

#[tauri::command]
fn secret_key_typed(typed: State<'_, TypedKey>) {
    typed.0.store(true, Ordering::SeqCst);
}

#[tauri::command]
async fn recover(
    app: AppHandle,
    password: Zeroizing<String>,
    secret_key: Zeroizing<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let opening = session.begin_open();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        session::recover(
            opening,
            &path,
            &password,
            &secret_key,
            &key_store,
            KdfParams::DEFAULT,
        )?;
        app.state::<TypedKey>().0.store(false, Ordering::SeqCst);
        tray::refresh(&app);
        Ok(())
    })
    .await
    .map_err(|e| format!("unlocking the vault failed: {e}"))?
}

#[tauri::command]
async fn change_password(
    app: AppHandle,
    current: Zeroizing<String>,
    new: Zeroizing<String>,
) -> Result<(), session::ChangeError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location()?;
        session::change_password(
            &session,
            &path,
            &current,
            &new,
            &key_store,
            KdfParams::DEFAULT,
        )
    })
    .await
    .map_err(|e| format!("changing the master password failed: {e}"))?
}

// Returns the path written, or null if the user cancelled. The UI suggests the name because it
// knows the local date; the path itself only ever comes from the dialog.
#[tauri::command]
async fn save_backup(
    app: AppHandle,
    window: WebviewWindow,
    name: String,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        // Checked only before the dialog, which stays open across a lock: refusing its Save then would
        // write nothing with no window left to say so. The copy needs no keys and stays encrypted.
        if !app.state::<Session>().is_unlocked() {
            return Err("the vault is locked".into());
        }
        let Some(dest) = dialog::save_backup(&window, &name) else {
            return Ok(None);
        };
        // Not run inside `with`: a stalled USB stick would hold the session, and every lock would
        // wait for it.
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        LockedVault::open(path)
            .and_then(|vault| vault.backup_to(&dest))
            .map_err(|e| e.to_string())?;
        Ok(Some(dest.display().to_string()))
    })
    .await
    .map_err(|e| format!("saving the backup failed: {e}"))?
}

/// False if the user cancelled.
#[tauri::command]
async fn restore_backup(window: WebviewWindow) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let Some(backup) = dialog::open_backup(&window) else {
            return Ok(false);
        };
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        session::restore(&backup, &path, &key_store).map(|()| true)
    })
    .await
    .map_err(|e| format!("restoring the backup failed: {e}"))?
}

// Returns the path written, or null if the user cancelled. `current` is the master password, left
// out only by the kit screen.
#[tauri::command]
async fn save_kit_pdf(
    app: AppHandle,
    window: WebviewWindow,
    date: String,
    current: Option<Zeroizing<String>>,
) -> Result<Option<String>, session::ChangeError> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location()?;
        session::hold_kit_key(
            &session,
            &path,
            current.as_ref().map(|password| password.as_str()),
            &key_store,
            KdfParams::DEFAULT,
        )?;
        let Some(dest) = dialog::save_kit(&window, &format!("sarout-emergency-kit-{date}.pdf"))
        else {
            drop(session.take_key());
            return Ok(None);
        };
        // The dialog outlives a lock, which drops the held key: unlike a backup, this file is
        // readable, so it isn't written for a user who may have left.
        let key = session
            .take_key()
            .ok_or("the vault was locked, so the emergency kit was not saved")?;
        session::write_kit(&dest, &kit_pdf::render(&key.to_kit_string(), &date))?;
        Ok(Some(dest.display().to_string()))
    })
    .await
    .map_err(|e| format!("saving the emergency kit failed: {e}"))?
}

// The path stays on this side: the page can't name a file to read or delete.
#[tauri::command]
async fn choose_import(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<import::Preview>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let token = session.begin_import()?;
        let Some(path) = dialog::open_export(&window) else {
            return Ok(None);
        };
        let staged = import::read(&path)?;
        let preview = session.with(|v| import::preview(v, &staged))?;
        session.stage(token, staged)?;
        Ok(Some(preview))
    })
    .await
    .map_err(|e| format!("reading the file failed: {e}"))?
}

#[tauri::command]
async fn run_import(app: AppHandle) -> Result<usize, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let session = app.state::<Session>();
        let (token, mut staged) = session.take_staged().ok_or("choose the file again")?;
        let logins = std::mem::take(&mut staged.logins);
        let added = session.with(|v| import::commit(v, &logins))?;
        // Kept without its logins, for `delete_import_file`. The import is done either way.
        let _ = session.stage(token, staged);
        Ok(added)
    })
    .await
    .map_err(|e| format!("importing failed: {e}"))?
}

#[tauri::command]
fn delete_import_file(session: State<'_, Session>) -> Result<(), String> {
    let (token, staged) = session.take_staged().ok_or("there is no imported file")?;
    if let Err(e) = std::fs::remove_file(&staged.path) {
        // Open in another program, say. Kept so the button can try again.
        let _ = session.stage(token, staged);
        return Err(format!("the file couldn’t be deleted: {e}"));
    }
    Ok(())
}

#[tauri::command]
fn cancel_import(session: State<'_, Session>) {
    session.cancel_import();
}

#[tauri::command]
async fn lock(app: AppHandle) -> Result<(), String> {
    // spawn_blocking: it waits for a copy in progress, and clearing may retry a busy clipboard.
    tauri::async_runtime::spawn_blocking(move || autolock::lock(&app, None))
        .await
        .map_err(|e| format!("locking failed: {e}"))
}

#[tauri::command]
fn lock_reason(last: State<'_, LastLock>) -> Option<autolock::Reason> {
    last.get()
}

#[tauri::command]
fn confirm_kit_saved(session: State<'_, Session>) -> Result<(), String> {
    // Only the kit screen, which follows a create or an unlock, may clear the marker.
    if !session.is_unlocked() {
        return Err("the vault is locked".into());
    }
    let path = default_vault_path().ok_or("APPDATA is not set")?;
    session::confirm_kit_saved(&path).map_err(|e| e.to_string())
}

fn parse_id(id: &str) -> Result<Uuid, String> {
    Uuid::parse_str(id).map_err(|_| "invalid item id".to_owned())
}

#[tauri::command]
fn list_items(session: State<'_, Session>) -> Result<Vec<session::ItemSummary>, String> {
    session.with(|v| session::summaries(v))
}

// The one command that returns secrets: the detail and edit screens display them.
#[tauri::command]
fn get_item(session: State<'_, Session>, id: String) -> Result<ItemData, String> {
    let id = parse_id(&id)?;
    session.with(|v| v.get_item(id).map(|item| item.data.clone()))
}

#[tauri::command]
fn save_item(
    session: State<'_, Session>,
    id: Option<String>,
    data: ItemData,
    loaded: Option<i64>,
) -> Result<String, String> {
    let id = id.as_deref().map(parse_id).transpose()?;
    session
        .with(|v| {
            // The browser extension may have saved the item since the form loaded it.
            if let (Some(id), Some(loaded)) = (id, loaded) {
                let stored = v.get_item(id).map_err(|e| e.to_string())?;
                if stored.updated_at != loaded {
                    return Err(
                        "This item changed while you were editing it. Cancel, then edit it again."
                            .into(),
                    );
                }
            }
            session::save(v, id, data)
        })
        .map(|id| id.to_string())
}

#[tauri::command]
fn delete_item(session: State<'_, Session>, id: String) -> Result<(), String> {
    let id = parse_id(&id)?;
    session.with(|v| v.delete_item(id))
}

// The write runs under the session lock: a lock that lands mid-copy waits for it, and the clear
// that follows every lock then removes the value. spawn_blocking: when another app holds the
// clipboard, opening it retries for up to 200 ms, which would freeze the window.
async fn copy_while_unlocked(
    app: AppHandle,
    value: impl FnOnce(&mut UnlockedVault) -> Result<Zeroizing<String>, String> + Send + 'static,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<Session>().with(|v| {
            let text = value(v)?;
            app.state::<Clipboard>().copy(&app, &text)
        })
    })
    .await
    .map_err(|e| format!("copying failed: {e}"))?
}

#[tauri::command]
async fn copy_item_field(app: AppHandle, id: String, field: session::Field) -> Result<(), String> {
    let id = parse_id(&id)?;
    copy_while_unlocked(app, move |v| session::field(v, id, field)).await
}

// For the edit form, which copies what is in its fields, saved or not (a password just generated).
#[tauri::command]
async fn copy_text(app: AppHandle, text: Zeroizing<String>) -> Result<(), String> {
    copy_while_unlocked(app, move |_| Ok(text)).await
}

// Needs no unlocked vault: it reads nothing from it.
#[tauri::command]
fn generate_password(options: GeneratorOptions) -> Result<Zeroizing<String>, String> {
    generate(&options, None).map_err(|e| e.to_string())
}

fn main() {
    let context = tauri::generate_context!();
    window::delete_autofill(&context.config().identifier);
    tauri::Builder::default()
        // Must be the first plugin. A second launch would open a second session next to the one
        // hidden in the tray; it shows that one instead.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            window::show(app)
        }))
        .manage(Session::default())
        .manage(LastLock::default())
        .manage(TypedKey::default())
        .manage(window::Restart::default())
        .manage(Clipboard::default())
        .setup(|app| {
            autolock::start(app.handle().clone());
            #[cfg(windows)]
            ipc::start(app.handle().clone());
            // Not fatal: at sign-in the taskbar may not be up yet. Without a tray, closing quits.
            if let Err(e) = tray::build(app.handle()) {
                eprintln!("no tray icon: {e}");
            }
            Ok(())
        })
        // With a tray, closing hides the window and locks: the app keeps running for the browser
        // extension, but a closed window must not leave the vault open. Quit is in the tray menu.
        .on_window_event(|window, event| {
            let app = window.app_handle();
            match event {
                WindowEvent::CloseRequested { api, .. }
                    if app.try_state::<tray::Tray>().is_some() =>
                {
                    api.prevent_close();
                    let _ = window.hide();
                    tray::lock_in_background(app, autolock::Reason::Closed);
                }
                WindowEvent::Destroyed => window::reopen(app),
                _ => {}
            }
        })
        .invoke_handler(tauri::generate_handler![
            vault_exists,
            create_vault,
            unlock,
            needs_secret_key,
            hello_status,
            set_hello,
            secret_key_typed,
            recover,
            change_password,
            save_backup,
            save_kit_pdf,
            restore_backup,
            choose_import,
            run_import,
            delete_import_file,
            cancel_import,
            lock,
            lock_reason,
            confirm_kit_saved,
            list_items,
            get_item,
            save_item,
            delete_item,
            generate_password,
            copy_item_field,
            copy_text
        ])
        .build(context)
        .expect("failed to build the Sarout desktop app")
        .run(|app, event| match event {
            // Restarting the window leaves none for a moment. `code` is set by Quit, which exits.
            RunEvent::ExitRequested {
                code: None, api, ..
            } if window::is_restarting(app) => api.prevent_exit(),
            // The event loop ends the process without dropping managed state, so the vault keys
            // would never be zeroized: lock explicitly on the way out.
            RunEvent::Exit => {
                app.state::<Session>().lock();
                clipboard::clear_before_exit(app);
            }
            _ => {}
        });
}
