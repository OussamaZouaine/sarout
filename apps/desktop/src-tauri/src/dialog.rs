//! The Windows file dialogs, opened from Rust so the page gets no file access of its own.

#[cfg(windows)]
mod native {
    use std::path::PathBuf;

    use tauri::WebviewWindow;

    fn backup_dialog(window: &WebviewWindow) -> rfd::FileDialog {
        rfd::FileDialog::new()
            .set_parent(window)
            .add_filter("Sarout backup", &["db"])
    }

    pub fn save_backup(window: &WebviewWindow, name: &str) -> Option<PathBuf> {
        backup_dialog(window)
            .set_title("Save a backup")
            .set_file_name(name)
            .save_file()
    }

    pub fn save_kit(window: &WebviewWindow, name: &str) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_parent(window)
            .add_filter("PDF", &["pdf"])
            .set_title("Save your emergency kit")
            .set_file_name(name)
            .save_file()
    }

    pub fn open_export(window: &WebviewWindow) -> Option<PathBuf> {
        rfd::FileDialog::new()
            .set_parent(window)
            .add_filter("Password export (CSV)", &["csv"])
            .set_title("Choose the exported passwords")
            .pick_file()
    }

    pub fn open_backup(window: &WebviewWindow) -> Option<PathBuf> {
        backup_dialog(window)
            .set_title("Restore from a backup")
            .pick_file()
    }
}

#[cfg(not(windows))]
mod native {
    use std::path::PathBuf;

    use tauri::WebviewWindow;

    pub fn save_backup(_: &WebviewWindow, _: &str) -> Option<PathBuf> {
        None
    }
    pub fn save_kit(_: &WebviewWindow, _: &str) -> Option<PathBuf> {
        None
    }
    pub fn open_export(_: &WebviewWindow) -> Option<PathBuf> {
        None
    }
    pub fn open_backup(_: &WebviewWindow) -> Option<PathBuf> {
        None
    }
}

pub use native::{open_backup, open_export, save_backup, save_kit};
