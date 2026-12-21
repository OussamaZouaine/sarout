//! Every lock throws the window's WebView away: its JavaScript strings can't be wiped, so ending
//! the renderer process is the only way to drop the secrets the UI was shown.

use std::sync::{Mutex, MutexGuard, PoisonError};

use tauri::{AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindowBuilder};

const LABEL: &str = "main";

/// Set from the moment the old window is destroyed until its replacement is in place.
#[derive(Default)]
pub struct Restart(Mutex<Option<Looks>>);

struct Looks {
    visible: bool,
    minimized: bool,
    maximized: bool,
    // Not read from a minimized or maximized window, whose geometry isn't the one to restore.
    geometry: Option<(PhysicalPosition<i32>, PhysicalSize<u32>)>,
}

impl Restart {
    fn pending(&self) -> MutexGuard<'_, Option<Looks>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

pub fn restart(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    // Read before taking the mutex: off the main thread these wait for it, and it may be waiting
    // for the mutex.
    let minimized = window.is_minimized().unwrap_or(false);
    let maximized = window.is_maximized().unwrap_or(false);
    let looks = Looks {
        visible: window.is_visible().unwrap_or(true),
        minimized,
        maximized,
        geometry: (!minimized && !maximized)
            .then(|| Some((window.outer_position().ok()?, window.inner_size().ok()?)))
            .flatten(),
    };
    {
        let restart = app.state::<Restart>();
        let mut pending = restart.pending();
        if pending.is_some() {
            return;
        }
        *pending = Some(looks);
    }
    if let Err(e) = window.destroy() {
        app.state::<Restart>().pending().take();
        eprintln!("could not restart the window: {e}");
    }
}

/// True while there is deliberately no window, so the app must not exit for lack of one.
pub fn is_restarting(app: &AppHandle) -> bool {
    app.state::<Restart>().pending().is_some()
}

/// Call once the old window is gone.
pub fn reopen(app: &AppHandle) {
    if !is_restarting(app) {
        return;
    }
    let app = app.clone();
    // Its own thread: building a window inside an event handler deadlocks on Windows.
    std::thread::spawn(move || create(&app));
}

pub fn show(app: &AppHandle) {
    if let Some(looks) = app.state::<Restart>().pending().as_mut() {
        looks.visible = true;
        looks.minimized = false;
        return;
    }
    match app.get_webview_window(LABEL) {
        Some(window) => {
            let _ = window.unminimize();
            let _ = window.show();
            let _ = window.set_focus();
        }
        // A restart failed to build one: try again.
        None => {
            *app.state::<Restart>().pending() = Some(Looks {
                visible: true,
                minimized: false,
                maximized: false,
                geometry: None,
            });
            reopen(app);
        }
    }
}

fn create(app: &AppHandle) {
    let built = app
        .config()
        .app
        .windows
        .first()
        .ok_or(tauri::Error::WindowNotFound)
        // Hidden until it has the old window's place, so it doesn't jump.
        .and_then(|config| {
            WebviewWindowBuilder::from_config(app, config)?
                .visible(false)
                .build()
        });
    let looks = app.state::<Restart>().pending().take();
    let (window, looks) = match (built, looks) {
        (Ok(window), Some(looks)) => (window, looks),
        (Err(e), _) => {
            eprintln!("could not reopen the window: {e}");
            return;
        }
        (Ok(_), None) => return,
    };
    if let Some((position, size)) = looks.geometry {
        let _ = window.set_position(position);
        let _ = window.set_size(size);
    }
    if looks.maximized {
        let _ = window.maximize();
    }
    if looks.visible {
        let _ = window.show();
        if looks.minimized {
            let _ = window.minimize();
        } else {
            let _ = window.set_focus();
        }
    }
}
