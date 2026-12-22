# Backup, restore and master password change

- Settings (`Settings.tsx`, sidebar) changes the master password and saves a backup. Restore is on the first screen (`Onboarding.tsx`), so it only shows while there is no vault: it never replaces one.
- Changing the password asks for the current one and runs on its own connection (`session::change_password`), because the session mutex must not be held for two KDF runs. The open session keeps working: vault keys don't change. A lock before the final write cancels the change, because the window that would report it is gone.
- A backup is a full `vault.db` (`LockedVault::backup_to`, outside the session mutex so a stalled USB stick can't delay a lock). The save dialog stays open across a lock, and Save then still writes the backup, written to a temp file next to the target and moved over it, so a failure keeps the previous backup. An older backup still opens with the older password.
- A new or restored vault moves a leftover `vault.db-journal` aside first (`persist_new`): SQLite would replay it into the new file and corrupt it.
- After a restore the app starts over: no stored Secret Key leads to `Recover.tsx`, a matching one to Unlock. A stored key of another vault refuses the restore, because the app only asks for a key when none is stored.
- File dialogs come from Rust (`dialog.rs`, `rfd`), so the page has no file permission and never names a path.
- Not built: plain-text or CSV export, scheduled backups, restoring over an existing vault, a CLI command.
