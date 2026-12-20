# Desktop auto-lock

`src-tauri/src/autolock.rs`, started from `main.rs` `setup`. Every path calls `autolock::lock(app, reason)`, which locks via `Session::lock()` (true only if it was unlocked) and only then sends the reason on the UI's channel.

- Idle: a thread polls every 5 s; system-wide idle (`GetLastInputInfo` vs `GetTickCount`, wrap-safe) at or over `IDLE_TIMEOUT` (10 min) locks. System-wide on purpose: using other apps counts as activity, like 1Password and Bitwarden. `GetTickCount` keeps counting through sleep, so a missed suspend message is still caught by the idle check after wake.
- Windows lock / sleep: a hidden top-level window (class `SaroutLockWatcher`, title `Sarout lock watcher`) on its own thread gets `WM_WTSSESSION_CHANGE` (`WTS_SESSION_LOCK`, via `WTSRegisterSessionNotification`) and `WM_POWERBROADCAST` (`PBT_APMSUSPEND`). Message-only windows get neither. If creating it fails, only the idle lock runs.
- UI: `main.tsx` passes a `Channel` to `watch_lock` on every page load (a `Channel` needs no capability, unlike events); a message switches to Unlock with a notice (`LOCK_NOTICES`).
- App close: `RunEvent::Exit` (earlier slice).

QA: post the messages to the watcher instead of locking the real session, e.g. `FindWindowW("SaroutLockWatcher", "Sarout lock watcher")` then `PostMessageW(hwnd, 0x2B1, 7, 0)` (session lock) or `(hwnd, 0x218, 4, 0)` (suspend). In PowerShell pass the title, not `$null`: `$null` becomes `""` and FindWindow finds nothing. The idle path can't be seen while someone uses the machine; a temporary short `IDLE_TIMEOUT` plus hands off works.

Not yet: a setting for the timeout, locking on Modern Standby screen-off without a session lock.
