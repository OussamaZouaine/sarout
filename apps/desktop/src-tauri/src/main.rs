#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

/// `%APPDATA%\Sarout\vault.db`, the same default path the CLI uses.
fn vault_path() -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("APPDATA")?)
            .join("Sarout")
            .join("vault.db"),
    )
}

#[tauri::command]
fn vault_exists() -> bool {
    vault_path().is_some_and(|p| p.is_file())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![vault_exists])
        .run(tauri::generate_context!())
        .expect("failed to run the Sarout desktop app");
}
