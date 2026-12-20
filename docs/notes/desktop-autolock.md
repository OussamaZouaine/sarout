# Desktop auto-lock

`src-tauri/src/autolock.rs`, started from `main.rs` `setup`. Every path calls `autolock::lock(app, reason)`, which locks via `Session::lock()` and sends the reason on the UI's channel only if that changed something.

- Race with unlock/create: `Session` keeps a lock epoch. `unlock`/`create_vault` take `begin_open()` before the KDF and store through `Opening::finish`, which refuses if a lock came in meanwhile (the vault is dropped). `lock()` returns true while an open is in flight, so the UI still leaves the screen; `main.tsx` also ignores an unlock reply that arrives after a later lock notice (`locks` ref).

- Idle: a thread polls every 5 s; system-wide idle (`GetLastInputInfo` vs `GetTickCount`, wrap-safe) at or over `IDLE_TIMEOUT` (10 min) locks. System-wide on purpose: using other apps counts as activity, like 1Password and Bitwarden. A missed suspend message is not reliably caught after wake: the input that wakes the machine resets the idle time.
- Windows lock / sleep: a hidden top-level window (class `SaroutLockWatcher`, title `Sarout lock watcher`) on its own thread gets `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK`, `WTS_REMOTE_DISCONNECT`, `WTS_CONSOLE_DISCONNECT`, `WTS_SESSION_LOGOFF`, via `WTSRegisterSessionNotification`, retried for a minute on a side thread because it fails before the session service is up at login) and `WM_POWERBROADCAST` (`PBT_APMSUSPEND`). Message-only windows get neither. If creating it fails, only the idle lock runs.
- UI: `main.tsx` passes a `Channel` to `watch_lock` on every page load (a `Channel` needs no capability, unlike events); a message switches to Unlock with a notice (`LOCK_NOTICES`).
- App close: `RunEvent::Exit` (earlier slice).

QA: post the messages to the watcher instead of locking the real session, e.g. `FindWindowW("SaroutLockWatcher", "Sarout lock watcher")` then `PostMessageW(hwnd, 0x2B1, 7, 0)` (session lock) or `(hwnd, 0x218, 4, 0)` (suspend). In PowerShell pass the title, not `$null`: `$null` becomes `""` and FindWindow finds nothing. The idle path can't be seen while someone uses the machine; a temporary short `IDLE_TIMEOUT` plus hands off works.

An auto-lock unmounts `ItemForm`: unsaved edits, including a just-generated password, are lost. Accepted for now.

Not yet: a setting for the timeout, locking on Modern Standby screen-off without a session lock, catching a sleep whose suspend message was missed (would need a resume check).
