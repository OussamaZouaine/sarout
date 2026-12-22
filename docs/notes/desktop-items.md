# Desktop item list and edit

Merged in PR #16. Commands (all fail with "the vault is locked" via `Session::with`):
- `list_items`: summaries only (id, kind, title, username, has_password, updated_at). Never a password, note body or TOTP secret.
- `get_item`: the only command that returns secrets; the detail pane loads it when an item is selected (for reveal), the edit form when editing.
- `save_item(id | null, data)`: add when `id` is null (first vault, backend stamps `created_at`), else update. Refuses a type change, because core `update_item` only keeps history and unknown fields when the type is unchanged.
- `delete_item`.

UI: `Vault.tsx` (sidebar with the kind filter and Lock, list pane with client-side search, detail pane, shortcuts, the one copy status message), `ItemDetail.tsx` (read-only view), `Monogram.tsx` (letter tile, hue hashed from the title), `ItemForm.tsx` (in the detail pane; the list is `inert` while it is open) (login/note add and edit; the loaded object is sent back whole so unknown fields and history survive), `items.ts` (types). The form is `noValidate` so a bare host like `github.com` saves; the Website field edits only the first URL.

Generator: `Generator.tsx` (characters or passphrase, live preview, Use fills the password and reveals it); options reset each time it opens and no generator history is kept (open question in CLAUDE.md). Enter inside the panel is swallowed so it cannot save the item.

Copy buttons (detail pane, form fields; the list copies by Ctrl+C / Ctrl+Shift+C because a listbox option can't hold buttons): `docs/notes/desktop-clipboard.md`.

Not yet: TOTP, more than one URL in the UI.
Known, from core: `list_items` fails on the first item that does not decrypt, so one corrupt item hides the list behind an error. Fix in core (skip or flag the bad row) in a later slice.
