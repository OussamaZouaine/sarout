# Memory scan after lock (Phase 2 acceptance)

**Result, 2026-12-21: not strictly met, one copy left.** After Lock, the reply that carried an opened item (with its password) is still in the app process, in WebView2's own memory. The renderer holds nothing.

Release build, Windows 11. Rerun: `node scripts/memory-scan/run.mjs` (build steps in its header). It makes a throwaway vault in a temp `APPDATA`, drives the window over CDP and reads the memory of `sarout-desktop.exe` and every WebView2 process.

Copies of the item password, 65 s after Lock (master password in brackets):

| Build | App process | Renderer | Browser |
|---|---|---|---|
| Before (`91e9eaa`) | 7 (1) | 2 (13) | 0 (8) |
| Freed blocks wiped | 6 (0) | 3 (13) | 0 (9) |
| Wiped, and WebView recreated on lock | 1 (0) | 0 (0) | 0 (1) |

While unlocked with the item open there are 10 copies in the app process. The script types the master password with `Input.insertText`, so the browser process copy may come from the debugging connection.

The two defences:

- `src-tauri/src/wipe.rs`: the global allocator zeroes every freed block. Covers Rust's heap only.
- `src-tauri/src/window.rs`: every lock destroys the window and builds a new one, which ends the renderer process (JavaScript strings can't be wiped).

## The copy that is left

The IPC response of `get_item`, as WebView2's host library buffered it inside our process. We can't free or wipe that memory. Not tried: keeping the password out of `get_item` until it is revealed, or encrypting secret fields across the IPC so these buffers only hold ciphertext.

Limits: one item. Not covered: copy to clipboard, the edit form, create vault, the pagefile and hibernation file.
