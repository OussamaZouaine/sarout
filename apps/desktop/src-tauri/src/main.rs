#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::io;
use std::path::{Path, PathBuf};

use sarout_core::{DpapiKeyStore, Error, KdfParams, create_account, default_vault_path};
use zeroize::Zeroizing;

// While this file exists the user hasn't confirmed saving the emergency kit (a crash or a closed
// window during onboarding); the unlock screen shows the kit again until they do.
fn kit_pending_marker(vault: &Path) -> PathBuf {
    vault.with_file_name("kit-pending")
}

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
        // The marker goes first so no crash can leave a vault without it; the exists check keeps an
        // existing, already confirmed vault from getting one.
        if path.exists() {
            return Err(Error::AlreadyExists.to_string());
        }
        let marker = kit_pending_marker(&path);
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        std::fs::write(&marker, b"").map_err(|e| e.to_string())?;
        let (vault, secret_key) = create_account(&path, &password, &key_store, KdfParams::DEFAULT)
            .map_err(|e| e.to_string())?;
        // Locked right away: nothing stays unlocked in memory until auto-lock exists.
        drop(vault);
        Ok(secret_key.to_kit_string())
    })
    .await
    .map_err(|e| format!("creating the vault failed: {e}"))?
}

#[tauri::command]
fn confirm_kit_saved() -> Result<(), String> {
    let path = default_vault_path().ok_or("APPDATA is not set")?;
    match std::fs::remove_file(kit_pending_marker(&path)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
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
