#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod session;

use sarout_core::{DpapiKeyStore, KdfParams, default_vault_path};
use session::Session;
use tauri::{AppHandle, Manager, RunEvent, State};
use zeroize::Zeroizing;

#[tauri::command]
fn vault_exists() -> bool {
    // exists(), not is_file(): create_account refuses any existing path, so onboarding couldn't succeed.
    default_vault_path().is_some_and(|p| p.exists())
}

/// Creates the vault and keeps it unlocked. Returns the emergency kit string, never the vault key.
// Async + spawn_blocking: a sync command runs on the main thread, and Argon2 would freeze the window.
// Zeroizing wipes only this copy of the password: the WebView and the IPC/serde buffers keep theirs.
#[tauri::command]
async fn create_vault(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<Zeroizing<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let (vault, kit) = session::create(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        app.state::<Session>().set(Some(vault));
        Ok(kit)
    })
    .await
    .map_err(|e| format!("creating the vault failed: {e}"))?
}

/// Unlocks the vault. Returns the emergency kit string while the kit is unconfirmed, else null.
#[tauri::command]
async fn unlock(
    app: AppHandle,
    password: Zeroizing<String>,
) -> Result<Option<Zeroizing<String>>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let (vault, kit) = session::unlock(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        app.state::<Session>().set(Some(vault));
        Ok(kit)
    })
    .await
    .map_err(|e| format!("unlocking the vault failed: {e}"))?
}

#[tauri::command]
fn lock(session: State<'_, Session>) {
    session.set(None);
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

fn main() {
    tauri::Builder::default()
        .manage(Session::default())
        .invoke_handler(tauri::generate_handler![
            vault_exists,
            create_vault,
            unlock,
            lock,
            confirm_kit_saved
        ])
        .build(tauri::generate_context!())
        .expect("failed to build the Sarout desktop app")
        .run(|app, event| {
            // The event loop ends the process without dropping managed state, so the vault keys
            // would never be zeroized: lock explicitly on the way out.
            if let RunEvent::Exit = event {
                app.state::<Session>().set(None);
            }
        });
}
