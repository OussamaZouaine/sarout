use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::clipboard;
use crate::session::Session;
use crate::window;

pub const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Idle,
    SessionLocked,
    Suspend,
    Tray,
    Closed,
    Browser,
}

/// Why the last lock happened (`None`: the user asked from the window), for the new window to show.
#[derive(Default)]
pub struct LastLock(Mutex<Option<Reason>>);

impl LastLock {
    pub fn get(&self) -> Option<Reason> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn set(&self, reason: Option<Reason>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = reason;
    }
}

/// Set once the window holds a typed Secret Key: the next automatic lock must restart it even
/// though no vault is open.
#[derive(Default)]
pub struct TypedKey(pub AtomicBool);

pub fn lock(app: &AppHandle, reason: impl Into<Option<Reason>>) {
    let reason = reason.into();
    // Swapped, so the idle poller restarts the window once and not on every tick.
    let typed = reason.is_some() && app.state::<TypedKey>().0.swap(false, Ordering::SeqCst);
    let session = app.state::<Session>();
    let was_unlocked = session.is_unlocked();
    let locked = session.lock();
    // The idle poller calls this every few seconds once the limit passes; an already locked
    // vault has nothing to clear (the lock that locked it cleared or is retrying), and a locked
    // or vault-less window is never restarted.
    // A lock from the window with no vault open is a fresh page saying hello while an older
    // unlock is still running: voiding that unlock is enough, and the reason it shows must stay.
    if !typed && (!locked || (reason.is_none() && !was_unlocked)) {
        return;
    }
    // After the session lock, never before: a copy in progress holds that lock, so by now its
    // value is on the clipboard for this clear to remove.
    clipboard::clear_soon(app);
    crate::tray::refresh(app);
    // Before the restart: the new page reads it as soon as it loads.
    app.state::<LastLock>().set(reason);
    window::restart(app);
}

/// Milliseconds since the last input, from two `GetTickCount` readings. The counter wraps every
/// ~49.7 days, so plain subtraction would underflow right after a wrap.
fn idle_ms(now: u32, last_input: u32) -> u32 {
    now.wrapping_sub(last_input)
}

#[cfg(windows)]
pub fn start(app: AppHandle) {
    win::start(app);
}

#[cfg(not(windows))]
pub fn start(_app: AppHandle) {}

#[cfg(windows)]
#[allow(unsafe_code)]
mod win {
    use std::sync::OnceLock;
    use std::thread;
    use std::time::Duration;

    use tauri::AppHandle;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PBT_APMSUSPEND,
        RegisterClassW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
        WNDCLASSW, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT, WTS_SESSION_LOCK,
        WTS_SESSION_LOGOFF,
    };
    use windows::core::w;

    use super::{IDLE_TIMEOUT, Reason, idle_ms, lock};

    const POLL: Duration = Duration::from_secs(5);

    // The window procedure is a plain function, so it reaches the app through a static.
    static APP: OnceLock<AppHandle> = OnceLock::new();

    pub fn start(app: AppHandle) {
        let idle_app = app.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(POLL);
                if system_idle() >= IDLE_TIMEOUT {
                    lock(&idle_app, Reason::Idle);
                }
            }
        });
        if APP.set(app).is_ok() {
            thread::spawn(watch_session);
        }
    }

    fn system_idle() -> Duration {
        let mut info = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a live LASTINPUTINFO with cbSize set, as the call requires.
        if !unsafe { GetLastInputInfo(&mut info) }.as_bool() {
            return Duration::ZERO;
        }
        // SAFETY: no arguments, no preconditions.
        let now = unsafe { GetTickCount() };
        Duration::from_millis(idle_ms(now, info.dwTime).into())
    }

    // A hidden top-level window: message-only windows (HWND_MESSAGE) get neither
    // WM_POWERBROADCAST nor session notifications. If any step fails, the idle timer still runs.
    fn watch_session() {
        let class = w!("SaroutLockWatcher");
        // SAFETY: plain Win32 calls with valid arguments; `wndproc` matches WNDPROC, and the
        // window and its message loop stay on this thread for the life of the process.
        unsafe {
            let Ok(module) = GetModuleHandleW(None) else {
                return;
            };
            let wc = WNDCLASSW {
                lpfnWndProc: Some(wndproc),
                hInstance: module.into(),
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassW(&wc) == 0 {
                return;
            }
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("Sarout lock watcher"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(module.into()),
                None,
            ) else {
                return;
            };
            register_session_notifications(hwnd);
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                DispatchMessageW(&msg);
            }
        }
    }

    // Fails when Sarout starts with Windows before the session service is ready, so it retries on
    // another thread for a minute while this one keeps pumping messages (and still sees sleep).
    fn register_session_notifications(hwnd: HWND) {
        // SAFETY: registering a live window of this process; the call has no other preconditions.
        if unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok() {
            return;
        }
        // HWND holds a raw pointer and isn't Send; the handle is valid process-wide.
        let raw = hwnd.0 as isize;
        thread::spawn(move || {
            for _ in 0..12 {
                thread::sleep(POLL);
                let hwnd = HWND(raw as *mut _);
                // SAFETY: as above; the window lives as long as the process.
                if unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok()
                {
                    return;
                }
            }
        });
    }

    extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        let reason = match (msg, wparam.0 as u32) {
            // Disconnects (closed RDP client, fast user switching) and logoff also leave the desk.
            (
                WM_WTSSESSION_CHANGE,
                WTS_SESSION_LOCK
                | WTS_REMOTE_DISCONNECT
                | WTS_CONSOLE_DISCONNECT
                | WTS_SESSION_LOGOFF,
            ) => Some(Reason::SessionLocked),
            (WM_POWERBROADCAST, PBT_APMSUSPEND) => Some(Reason::Suspend),
            _ => None,
        };
        if let (Some(reason), Some(app)) = (reason, APP.get()) {
            lock(app, reason);
        }
        // SAFETY: forwards this window's own message unchanged.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_time_survives_the_tick_counter_wrapping() {
        assert_eq!(idle_ms(5_000, 2_000), 3_000);
        assert_eq!(idle_ms(1_000, u32::MAX - 999), 2_000);
    }
}
