use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use crate::autolock::{self, Reason};
use crate::session::Session;

pub struct Tray {
    icon: TrayIcon,
    status: MenuItem<Wry>,
    lock: MenuItem<Wry>,
}

pub fn build(app: &AppHandle) -> tauri::Result<()> {
    let status = MenuItem::with_id(app, "status", "Locked", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Sarout", true, None::<&str>)?;
    let lock = MenuItem::with_id(app, "lock", "Lock now", false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Sarout", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[
            &status,
            &PredefinedMenuItem::separator(app)?,
            &open,
            &lock,
            &PredefinedMenuItem::separator(app)?,
            &quit,
        ],
    )?;
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Sarout: locked")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show(app),
            "lock" => autolock::lock(app, Reason::Tray),
            // Exit runs RunEvent::Exit, which locks the vault and clears our clipboard copy.
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    let icon = builder.build(app)?;
    app.manage(Tray { icon, status, lock });
    Ok(())
}

/// Call after anything that can lock or unlock the vault.
pub fn refresh(app: &AppHandle) {
    let Some(tray) = app.try_state::<Tray>() else {
        return;
    };
    let unlocked = app.state::<Session>().is_unlocked();
    let state = if unlocked { "unlocked" } else { "locked" };
    // Cosmetic: a failed menu update must not fail the lock or unlock that triggered it.
    let _ = tray
        .status
        .set_text(if unlocked { "Unlocked" } else { "Locked" });
    let _ = tray.lock.set_enabled(unlocked);
    let _ = tray.icon.set_tooltip(Some(format!("Sarout: {state}")));
}

pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
