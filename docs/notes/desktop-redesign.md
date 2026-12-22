# Desktop design

The first redesign (PR #22: khatam lock animation, Majorelle palette, top toolbar) was replaced on 2026-12-22 by the neutral design below. The user wants modern and clean.

- Window: 1040x700, min 900x620 (`tauri.conf.json`). Pages never scroll at the minimum size; the item list scrolls inside its pane, and the detail pane when the generator is open.
- Icon: a plain white key whose hole is an eight-point star. Microsoft's icon guidelines ask for one literal object and no letters, and no rival compared (1Password, Proton Pass, Keeper, NordPass, Dashlane, Bitwarden) uses a plain key.
- Frame: pure greys. Blue is only for the primary action, focus, the bare logo, digits and the clipboard ring; the list selection is grey (1Password, Apple Passwords). Item tiles carry the colour.
- Vault: 180px sidebar (filters with counts, Settings, Lock), 300px list with 54px rows (Proton Pass) and one "New item" menu (`components/ui/dropdown-menu.tsx`), detail pane.
- Settings: opens in the detail pane with the list inert, like a form (`Settings.tsx`); disabled while an item is being edited.
- Gate: one centred column with the app icon (`AppIcon` in `Logo.tsx`); the button shows progress.
- Motion: only answers an action. Right password: the key becomes a check, like the copy buttons (`checkDrawn()` waits 350 ms, not at all with reduced motion; the user rejected a quarter turn), then the vault fades in. Wrong password: the key jiggles and the field at fault shakes; clearing `error` on submit is what restarts them. Selection, search, filters and lock stay instant.
- Corners: 8px controls, 12px cards. `--radius-2xl` equals `--radius` on purpose, because the preset gives controls 2xl.
- Rejected: the letter seen (س) drawn as a key on a blue rail (user: "looks weird"), khatam as the bow (a gear when small), a keyhole in an arch (generic), website logos in the list (fetching them reveals which sites are used).
- Type: native Windows faces, nothing bundled: Segoe UI Variable for the UI, Cascadia Mono for secrets (keeps 0/O and 1/l/I apart).
- Passwords: `Secret.tsx` colours digits (`--digit`) and symbols (`--symbol`); `--brass` is only for the Secret Key.
- Clipboard: one countdown pill (`Vault.tsx`, `.drain`), copy buttons swap to a check (`CopyButton.tsx`, `.pop-in`), buttons scale 0.96 on press.

## Research (docs and public source, see the PR for links)

- Three panes with read-only detail and a separate Edit (1Password Ctrl+E, Apple, Bitwarden). Explicit copy buttons, not click-to-copy (Bitwarden; KeePassXC turned double-click-copy off by default).
- Shortcuts: Ctrl+F search, Ctrl+L lock (Bitwarden, KeePassXC), Ctrl+E edit, Ctrl+C username and Ctrl+Shift+C password (1Password), Ctrl+N new.
- Bitwarden colors passwords: monospace, digits in primary, symbols in danger color. Toast "Password copied". KeePassXC shows a clipboard countdown bar and clears only if unchanged.
- Detail order (Bitwarden): username, password, website, notes, then created/updated and password history.
- List keyboard: APG listbox (Up/Down, Home/End, aria-activedescendant).
