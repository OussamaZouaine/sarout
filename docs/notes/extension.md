# Browser extension notes

Rules for filling: `docs/FILL.md`. Messages to the app: `docs/PROTOCOL.md`.

## Files (`apps/extension`)

- `entrypoints/popup`: the list. It sends `list_logins` and `fill` to the background script.
- `entrypoints/background.ts`: routes messages, injects the scripts, calls the host (one `sendNativeMessage` per request, so no long-lived host process).
- `frames.ts`: one pending job per tab; decides which frame gets an answer, and tries the frames in turn. `logins.ts`: calls to the app.
- `entrypoints/find-login.ts`, `fill-login.ts`: run on demand, the first in every frame, the second only in the frames of the picked origin. `fields.ts`: which fields, and whether they are visible.

Phase 4: `entrypoints/page.content.ts` (every https page) starts `inline.ts` (the field menu's page side) and watches submits (`capture.ts`); `menu-sessions.ts` and `menu.ts` serve `entrypoints/menu`, `save.ts` serves `entrypoints/prompt`; `overlay.ts` puts both over the page.

Minimum versions: Chrome 126 (`URL.parse`), Firefox 140 (asks the user about data collection itself; the manifest declares logins and site addresses, which go to the app).

## Testing against a real browser

Set up as in CLAUDE.md (temp `APPDATA`, installed Sarout quit), plus `cargo build -p sarout-host -p sarout-desktop`, Vite on port 1420 and `installer/register-dev.ps1` (then `-Undo`). Wait for the UI to load before calling `create_vault` over CDP: each page load locks the vault.

- **Fake sites:** a local TLS server with a self-signed certificate, and every host mapped to it. Pages can't be read across frames, so let each one report its `input` events to the server.
- **Chrome:** branded builds ignore `--load-extension`. Start with `--remote-debugging-pipe --enable-unsafe-extension-debugging`, load with `Extensions.loadUnpacked`, and open the real popup with `Extensions.triggerAction` on the target of type `tab` (opening `popup.html` as a page is not the same: it grants no `activeTab` and is itself the active tab). Map hosts with `--host-resolver-rules="MAP * 127.0.0.1" --ignore-certificate-errors`. Chrome upgrades `http` to `https` by itself.
- **Firefox:** unpack Mozilla's installer with `/ExtractDir=<dir>` (a path without spaces; nothing is installed). Start with `--headless --no-remote --profile <temp> --marionette` and `MOZ_REMOTE_ALLOW_SYSTEM_ACCESS=1`; prefs `network.dns.forceResolve=127.0.0.1` and `network.stricttransportsecurity.preloadlist=false`. `Addon:Install` with `temporary: true`, then open the popup from the chrome context with `browserActionFor(extension).openPopup(window, false)`.
- **Zen:** as Firefox, with the installed `zen.exe`. Open a new tab first (`WebDriver:NewWindow`): the start tab is Zen's hidden empty tab, where `sender.tab` is undefined, so no menu or prompt ever opens.
