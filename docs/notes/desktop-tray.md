# Desktop tray

`src-tauri/src/tray.rs`. Menu: status line (Locked/Unlocked, disabled), Open Sarout, Lock now (enabled only while unlocked), Quit Sarout. Left click shows the window; the tooltip reads `Sarout: locked` or `Sarout: unlocked`.

- Closing the window hides it (`WindowEvent::CloseRequested` in `main.rs`); only Quit exits, through `RunEvent::Exit`, which locks and clears our clipboard copy. Why: auto-lock, the 30 s clipboard clear and the Phase 3 extension need the app running.
- `tray::refresh(app)` must run after anything that locks or unlocks: `create_vault`, `unlock`, the `lock` command and `autolock::lock` call it. Lock now goes through `autolock::lock(Reason::Tray)`, so the UI returns to Unlock with "Locked from the tray."
- `tauri-plugin-single-instance` (first plugin): a second launch shows the running window and exits.

QA: `CloseMainWindow()` now only hides the window, so stop a QA app with `Stop-Process` (that skips the exit lock, which is fine for a temp profile). The Windows 11 taskbar on this machine does not expose tray icons to UI Automation; the tooltip text can be read from the shell's ToolTip element right after it changes, and the menu clicks (Open, Lock now, Quit) need a manual check.
