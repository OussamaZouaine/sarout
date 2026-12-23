# Desktop item list and edit

Merged in PR #16. Commands (all fail with "the vault is locked" via `Session::with`):
- `list_items`: summaries only (id, kind, title, username, has_password, updated_at). Never a password, note body or TOTP secret.
- `get_item`: the only command that returns secrets; the detail pane loads it when an item is selected (for reveal), the edit form when editing.
- `save_item(id | null, data)`: add when `id` is null (first vault, backend stamps `created_at`), else update. Refuses a type change, because core `update_item` only keeps history and unknown fields when the type is unchanged.
- `delete_item`.

UI: `Vault.tsx` (sidebar with the kind filter and Lock, list pane with client-side search, detail pane, shortcuts, the one copy status message), `ItemDetail.tsx` (read-only view), `Monogram.tsx` (letter tile, hue hashed from the title), `ItemForm.tsx` (in the detail pane; the list is `inert` while it is open) (login/note add and edit; the loaded object is sent back whole so unknown fields and history survive), `items.ts` (types). The form is `noValidate` so a bare host like `github.com` saves; the Website field edits only the first URL.

Generator: `Generator.tsx` (characters or passphrase, live preview, Use fills the password and reveals it); options reset each time it opens, and what it makes is not kept. Passwords generated in the browser are: `generated` items, the 50 newest (`session::remember_generated`), listed under **Generated**, which "All" leaves out. `save_item` refuses when the item changed since the form loaded it (`loaded`), since the extension saves too. Enter inside the panel is swallowed so it cannot save the item.

Copy buttons (detail pane, form fields; the list copies by Ctrl+C / Ctrl+Shift+C because a listbox option can't hold buttons): `docs/notes/desktop-clipboard.md`.

Not yet: TOTP, more than one URL in the UI.
Unreadable rows (damaged, or saved by a newer version) don't hide the list: core `list_items` returns them apart (`Listing.unreadable`), the UI shows each as an "Unreadable item" row (`UnreadableItem.tsx`) that can only be deleted, and `sarout list` prints them last. A row whose id is not a UUID shows up but can't be deleted.
