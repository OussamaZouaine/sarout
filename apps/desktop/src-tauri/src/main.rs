#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod session;

use sarout_core::{DpapiKeyStore, KdfParams, default_vault_path};
use zeroize::Zeroizing;

#[tauri::command]
fn vault_exists() -> bool {
    // exists(), not is_file(): create_account refuses any existing path, so onboarding couldn't succeed.
    default_vault_path().is_some_and(|p| p.exists())
}

/// Returns the emergency kit string, never the vault key.
// Async + spawn_blocking: a sync command runs on the main thread, and Argon2 would freeze the window.
// Zeroizing wipes only this copy of the password: the WebView and the IPC/serde buffers keep theirs.
#[tauri::command]
async fn create_vault(password: Zeroizing<String>) -> Result<Zeroizing<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = default_vault_path().ok_or("APPDATA is not set")?;
        let key_store = DpapiKeyStore::default_location().map_err(|e| e.to_string())?;
        let (vault, kit) = session::create(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        // Locked right away: nothing stays unlocked in memory until auto-lock exists.
        drop(vault);
        Ok(kit)
    })
    .await
    .map_err(|e| format!("creating the vault failed: {e}"))?
}

#[tauri::command]
fn confirm_kit_saved() -> Result<(), String> {
    let path = default_vault_path().ok_or("APPDATA is not set")?;
    session::confirm_kit_saved(&path).map_err(|e| e.to_string())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            vault_exists,
            create_vault,
            confirm_kit_saved
        ])
        .run(tauri::generate_context!())
        .expect("failed to run the Sarout desktop app");
}
