# Desktop tray

`src-tauri/src/tray.rs`. Menu: status line (Locked/Unlocked, disabled), Open Sarout, Lock now (enabled only while unlocked), Quit Sarout. Left click shows the window; the tooltip reads `Sarout: locked` or `Sarout: unlocked`.

- Closing the window hides it and locks (`Reason::Closed`, "Locked when the window was closed."); Quit exits through `RunEvent::Exit`. Why: the Phase 3 extension needs the app running, but a closed window must not leave the vault open (PLAN: lock on close). Without a tray (build failed, no icon) closing quits.
- `tray::refresh(app)` (runs on the main thread, so racing refreshes show the last state) must run after anything that locks or unlocks: `create_vault`, `unlock`, `recover`, the `lock` command and `autolock::lock` call it. Lock now goes through `autolock::lock(Reason::Tray)`, so the new window shows Unlock with "Locked from the tray."
- `tauri-plugin-single-instance` (first plugin): a second launch shows the running window and exits.

QA: `CloseMainWindow()` now only hides the window, so stop a QA app with `Stop-Process` (that skips the exit lock, which is fine for a temp profile). The Windows 11 taskbar on this machine does not expose tray icons to UI Automation; the tooltip text can be read from the shell's ToolTip element right after it changes, and the menu clicks (Open, Lock now, Quit) need a manual check.
