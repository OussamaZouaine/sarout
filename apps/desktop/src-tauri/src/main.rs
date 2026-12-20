#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn vault_exists() -> bool {
    sarout_core::default_vault_path().is_some_and(|p| p.is_file())
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![vault_exists])
        .run(tauri::generate_context!())
        .expect("failed to run the Sarout desktop app");
}
