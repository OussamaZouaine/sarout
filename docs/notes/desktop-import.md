# Import from a browser

- Settings → Import passwords (`Import.tsx`, also on the empty vault) reads a browser's CSV export: Chrome, Edge and Brave (`name,url,username,password,note`), Firefox (`url,username,password,…`). Columns are found by header name. Reading a browser's own password store is out: it means defeating its encryption.
- `src-tauri/src/import.rs` reads the file picked by a Rust dialog, so the page never sees a password or names a path. Between preview and confirm the logins sit in `Session`, which drops them on lock.
- A file with data in any other column is refused (another manager's notes or codes would be dropped, then deleted with the CSV).
- Skipped: a row with the same host, username and password as a saved login and no note that login lacks, rows without a password, and Firefox's `chrome://FirefoxAccounts` row (sync tokens). Another password for a saved account becomes a second login; nothing is overwritten.
- The write is one transaction (`UnlockedVault::add_items`). "Delete the file" removes the CSV for good, not to the Recycle Bin.
- Not built: Bitwarden and other managers, cards, addresses, TOTP columns.
- QA: CDP can't drive the file dialog; set its file name box with `WM_SETTEXT` and press Open with `BM_CLICK`.
