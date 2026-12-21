# Desktop auto-lock

`src-tauri/src/autolock.rs`, started from `main.rs` `setup`. Every path, including the `lock` command (reason `None`), calls `autolock::lock(app, reason)`. If `Session::lock()` changed something, it stores the reason (`LastLock`) and `window::restart` destroys the window and builds a new one (why: `memory-scan.md`). An automatic lock also restarts a window holding a typed Secret Key (`TypedKey`, set by `secret_key_typed` from `Recover.tsx`), even though no vault is open.

- Race with unlock/create: `Session` keeps a lock epoch. `unlock`/`create_vault`/`recover` take `begin_open()` before the KDF and store through `Opening::finish`, which refuses if a lock came in meanwhile (the vault is dropped). `lock()` returns true while an open is in flight, so the window showing that unlock is replaced too.

- Idle: a thread polls every 5 s; system-wide idle (`GetLastInputInfo` vs `GetTickCount`, wrap-safe) at or over `IDLE_TIMEOUT` (10 min) locks. System-wide on purpose: using other apps counts as activity, like 1Password and Bitwarden. A missed suspend message is not reliably caught after wake: the input that wakes the machine resets the idle time.
- Windows lock / sleep: a hidden top-level window (class `SaroutLockWatcher`, title `Sarout lock watcher`) on its own thread gets `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK`, `WTS_REMOTE_DISCONNECT`, `WTS_CONSOLE_DISCONNECT`, `WTS_SESSION_LOGOFF`, via `WTSRegisterSessionNotification`, retried for a minute on a side thread because it fails before the session service is up at login) and `WM_POWERBROADCAST` (`PBT_APMSUSPEND`). Message-only windows get neither. If creating it fails, only the idle lock runs.
- UI: each new page calls `lock`, then `lock_reason`, and shows Unlock with the matching notice (`LOCK_NOTICES`). The window keeps its place and visibility, except that one locked while minimized or maximized comes back with the default size once restored.
- `window.rs` gotchas: the new window is built from the `Destroyed` event on its own thread (building inside the handler deadlocks on Windows), and `ExitRequested` is refused while a restart is pending.
- App close: `RunEvent::Exit` (earlier slice).

QA: post the messages to the watcher instead of locking the real session, e.g. `FindWindowW("SaroutLockWatcher", "Sarout lock watcher")` then `PostMessageW(hwnd, 0x2B1, 7, 0)` (session lock) or `(hwnd, 0x218, 4, 0)` (suspend). In PowerShell pass the title, not `$null`: `$null` becomes `""` and FindWindow finds nothing. The idle path can't be seen while someone uses the machine; a temporary short `IDLE_TIMEOUT` plus hands off works.

An auto-lock unmounts `ItemForm`: unsaved edits, including a just-generated password, are lost. Accepted for now.

Not yet: a setting for the timeout, locking on Modern Standby screen-off without a session lock, catching a sleep whose suspend message was missed (would need a resume check).
