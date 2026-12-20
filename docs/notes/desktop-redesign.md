# Desktop redesign (built, PR pending; branch `feat/desktop-redesign`)

Goal (user, 2026-12-20): a distinctive, vault-logical UI for every screen; the window sized so pages never scroll (only the item list scrolls inside its pane).

Phases (one or more commits each):

1. ✅ Window 1040x700, min 900x620 (`tauri.conf.json`); palette and fonts (`index.css`, Geist removed).
2. ✅ Gate screens: `Gate.tsx` (`Gate` layout, `GateHeader`), `Khatam.tsx` (states still/turning/open, `shake` counter keys the svg; CSS in `index.css`). `Unlock` waits `KHATAM_OPEN_MS` before `onUnlocked` unless reduced motion. `EmergencyKit` takes an optional `step`.
3. ✅ Vault: toolbar + list pane + read-only detail pane, edit/new in the pane, shortcuts (see `docs/notes/desktop-items.md`). At the 900x620 minimum the page fits; only the detail pane scrolls, when the generator is open.
4. ✅ Clipboard pill (`Vault.tsx`; CSS `.toast-in`, `.drain` in `index.css`), copy-check `.pop-in` (`CopyButton.tsx`), colored passwords (`Secret.tsx`, detail reveal and generator preview), button press scale 0.96 (`components/ui/button.tsx`).

## Design plan

- Identity: "sarout" is Darija for key; the logo's bow is a khatam (two overlapping squares). The khatam is the one bold element, as the lock mechanism (`Khatam.tsx`, CSS keyframes): still while locked, the squares counter-rotate while the KDF runs, they fold into one square as the key turns (rotateY) on success (~450 ms before the vault shows), a small rotation shake on a wrong password. Reduced motion: no rotation, crossfade.
- Type: native Windows faces, no bundled font: `Segoe UI Variable Text/Display` (fallback Segoe UI, system-ui) for UI; `Cascadia Mono, Consolas` for secrets (unambiguous 0/O, 1/l/I). Drop `@fontsource-variable/geist`.
- Color (oklch, shadcn vars in `index.css`): light = cool plaster background `0.975 0.005 275`, white cards, ink `0.2 0.03 275`, Majorelle-blue primary `0.49 0.2 272`; dark = indigo ink `0.17 0.025 272`, cards `0.21 0.03 272`, primary `0.66 0.17 272`. Extra tokens: `--pane` (list pane), `--brass` (key/secret key only), `--digit` (blue) and `--symbol` (amber) for colored passwords.
- Layout: toolbar (logo, search with Ctrl+F, New, Lock) over two panes: list (~320 px, filter All / Logins / Notes, monogram tiles, scrolls) and a read-only detail pane (username, password, website, notes, then a created/edited footer) with an Edit button; edit and new replace the detail pane with the form (Save / Cancel / Delete). Empty vault and no selection get their own detail-pane states. Gate screens (onboarding, kit, unlock) share one centered layout with the khatam; onboarding is a real 2-step sequence (password, then kit).
- Clipboard: one countdown pill at the bottom ("Password copied", draining bar over 30 s, role=status); copy buttons swap to a check (scale 0.25 to 1, blur 4px to 0, cubic-bezier(0.2, 0, 0, 1)). Buttons scale 0.96 on press. No animation on frequent/keyboard actions (selection, list).

## Research (docs and public source, see the PR for links)

- Three panes with read-only detail and a separate Edit (1Password Ctrl+E, Apple, Bitwarden). Explicit copy buttons, not click-to-copy (Bitwarden; KeePassXC turned double-click-copy off by default).
- Shortcuts: Ctrl+F search, Ctrl+L lock (Bitwarden, KeePassXC), Ctrl+E edit, Ctrl+C username and Ctrl+Shift+C password (1Password), Ctrl+N new.
- Bitwarden colors passwords: monospace, digits in primary, symbols in danger color. Toast "Password copied". KeePassXC shows a clipboard countdown bar and clears only if unchanged.
- Detail order (Bitwarden): username, password, website, notes, then created/updated and password history.
- List keyboard: APG listbox (Up/Down, Home/End, aria-activedescendant).
