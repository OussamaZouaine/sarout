# Memory scan after lock (Phase 2 acceptance)

**Result, 2026-12-21: not met.** After Lock, the password of an item that had been opened is still in the memory of both the app process and the WebView2 renderer, 65 s later.

Release build at `91e9eaa`, Windows 11. Rerun: `node scripts/memory-scan/run.mjs` (build steps in its header). It makes a throwaway vault in a temp `APPDATA`, drives the window over CDP and reads the memory of `sarout-desktop.exe` and every WebView2 process.

Copies of the item password (UTF-8; no UTF-16 copies):

| Step | App (Rust) | Renderer | Browser |
|---|---|---|---|
| Locked, never unlocked | 0 | 0 | 0 |
| Unlocked, list only | 0 | 0 | 0 |
| Item open, hidden | 12 | 2 | 1 |
| Password shown | 12 | 3 | 1 |
| 5 s after Lock | 7 | 3 | 0 |
| 65 s after Lock | 7 | 2 | 0 |

Master password, 65 s after Lock (both encodings): app 1, renderer 13, browser 8. The script types it with `Input.insertText`, so the WebView2 copies may partly come from the debugging connection; the app process copy does not depend on that.

Limits: one item; two runs, both failing with the same app-process counts (the table is the second). Not covered: copy to clipboard, the edit form, create vault, auto-lock and tray lock paths, the pagefile and hibernation file.

## Likely causes (not proven)

- App process: copies appear only after `get_item`, so probably the IPC response and serialisation buffers, which are freed without being wiped.
- Renderer: JavaScript strings can't be wiped; React dropping the state leaves them in the heap.

## Candidate fixes (none tried)

- App: a global allocator that zeroes every freed block.
- WebView: destroy and recreate the window's WebView on lock, so the renderer process ends.
