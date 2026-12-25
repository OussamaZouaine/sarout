# Desktop clipboard copy

Commands: `copy_item_field(id, field: "username" | "password")` reads the value in the backend (the list never holds a password); `copy_text(text)` serves the edit form, which copies its current field values, saved or not. Both go through `src-tauri/src/clipboard.rs`; the UI pieces are `src/CopyButton.tsx` and `src/copy.ts`, which takes over a native Ctrl+C or Ctrl+X on the kit screen and on a revealed password in the edit form. Other text (notes, usernames, a Secret Key typed in `Recover.tsx`) still copies natively, without the clear.

How the clear works:
- Each copy records the clipboard sequence number (`GetClipboardSequenceNumber`). After 30 s, on lock (button, auto-lock, page load) and on exit, the clipboard is emptied only if the number is unchanged, so anything copied since, in any app, is kept. The secret itself is never held for the timer.
- Copies write inside `Session::with` (`copy_while_unlocked` in `main.rs`) and every lock path clears after `Session::lock`, never before: a lock landing mid-copy then waits for the write and its clear removes it. Both copy commands refuse while locked.
- The number must be read after `CloseClipboard`: closing adds the text formats Windows derives from `CF_UNICODETEXT` and bumps it by 3.
- Each copy also places `ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` = 0 and `CanUploadToCloudClipboard` = 0, so it stays out of Win+V history and cloud sync. A copy fails rather than go out without them.

Test: `clipboard::win::clears_only_its_own_copy` uses the real clipboard and is `#[ignore]`d; run it with `cargo test -p sarout-desktop -- --include-ignored`. It overwrites your clipboard.

QA: read the clipboard with PowerShell `Get-Clipboard`, the formats with `[Windows.Forms.Clipboard]::GetDataObject().GetFormats()`. The QA copies overwrite your own clipboard; anything you copy during a 30 s wait correctly survives it.

Limits: the memory Windows frees on clear is not zeroed; a process killed outright (not closed) skips the clear on exit; a clipboard tool that re-places our text after we close changes the number, so that copy is never cleared (the exclusion marker asks such tools to skip it).
