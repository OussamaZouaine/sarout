//! Every lock throws the window's WebView away: its JavaScript strings can't be wiped, so ending
//! the renderer process is the only way to drop the secrets the UI was shown.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, WebviewWindow, WebviewWindowBuilder,
};

use crate::tray::Tray;

const LABEL: &str = "main";

/// Set from the moment the old window is destroyed until its replacement is in place.
#[derive(Default)]
pub struct Restart(Mutex<Option<Looks>>);

struct Looks {
    visible: bool,
    minimized: bool,
    maximized: bool,
    // An automatic lock must not pull the window over whatever the user is doing.
    focused: bool,
    // A minimized window reports neither. A maximized one keeps its position, so it goes back to
    // its monitor, but not its size.
    position: Option<PhysicalPosition<i32>>,
    size: Option<PhysicalSize<u32>>,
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
        // Not `is_focused()`: it is false while the WebView has the keyboard.
        focused: foreground::is(&window),
        // The offset keeps the restored title bar clear of the monitor's corner.
        position: (!minimized)
            .then(|| window.outer_position().ok())
            .flatten()
            .map(|p| {
                let inset = if maximized { 64 } else { 0 };
                PhysicalPosition::new(p.x + inset, p.y + inset)
            }),
        size: (!minimized && !maximized)
            .then(|| window.inner_size().ok())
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
        looks.focused = true;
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
                focused: true,
                position: None,
                size: None,
            });
            reopen(app);
        }
    }
}

fn build(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .first()
        .ok_or(tauri::Error::WindowNotFound)?;
    // Hidden until it has the old window's place, so it doesn't jump.
    WebviewWindowBuilder::from_config(app, config)?
        .visible(false)
        .build()
}

fn create(app: &AppHandle) {
    let foreground = foreground::current();
    let mut built = build(app);
    // WebView2 can fail for a moment (suspending, low memory). The restart stays pending meanwhile.
    for _ in 0..3 {
        let Err(e) = &built else { break };
        eprintln!("could not reopen the window, retrying: {e}");
        std::thread::sleep(Duration::from_secs(1));
        built = build(app);
    }
    let looks = app.state::<Restart>().pending().take();
    let (window, looks) = match (built, looks) {
        (Ok(window), Some(looks)) => (window, looks),
        (Err(e), _) => {
            eprintln!("could not reopen the window: {e}");
            // With a tray, Open tries again. Without one nothing could bring the window back.
            if app.try_state::<Tray>().is_none() {
                app.exit(1);
            }
            return;
        }
        (Ok(_), None) => return,
    };
    if let Some(position) = looks.position {
        let _ = window.set_position(position);
    }
    if let Some(size) = looks.size {
        let _ = window.set_size(size);
    }
    if looks.maximized {
        let _ = window.maximize();
    }
    if looks.visible {
        let _ = window.show();
        if looks.minimized {
            let _ = window.minimize();
        } else if looks.focused {
            let _ = window.set_focus();
        }
    }
    // Showing a window activates it, so hand the keyboard back.
    if !looks.focused {
        foreground::restore(foreground);
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod foreground {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

    pub fn current() -> HWND {
        // SAFETY: no arguments, no preconditions.
        unsafe { GetForegroundWindow() }
    }

    pub fn is(window: &tauri::WebviewWindow) -> bool {
        window.hwnd().is_ok_and(|h| h.0 == current().0)
    }

    pub fn restore(window: HWND) {
        // SAFETY: a stale or null handle makes the call fail, nothing more.
        let _ = unsafe { SetForegroundWindow(window) };
    }
}

#[cfg(not(windows))]
mod foreground {
    pub fn current() {}
    pub fn is(window: &tauri::WebviewWindow) -> bool {
        window.is_focused().unwrap_or(false)
    }
    pub fn restore((): ()) {}
}
