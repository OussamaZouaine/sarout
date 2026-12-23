# Sarout native messaging protocol

How the browser extension asks the desktop app for logins.

```
extension ──stdio──> sarout-host.exe ──named pipe──> desktop app (holds the vault)
```

The host forwards frames and nothing else: it holds no keys and no state, and it never parses a request. It opens a new pipe connection for each request and closes it after the response, so the app frees (and wipes) its pipe buffer right away, and an app started or restarted in between is found.

## Framing

Both links use the same frame: a 4-byte little-endian length, then that many bytes of UTF-8 JSON.

| Direction | Limit |
|---|---|
| request | 64 KiB |
| response | 1,000,000 bytes (browsers reject host messages over 1 MB) |

A frame over the limit closes the connection.

**One response per request, in order.** The app never sends anything unasked, and a client must read the response before sending the next request. The host relies on this: it uses one synchronous pipe handle, where a blocked read would stall a write.

## Messages

A request is one JSON object with an `id` (number or string), a `type` and the type's fields. The response echoes the `id` and has either `result` or `error`.

```json
{"id": 1, "type": "get_login", "url": "https://github.com/login", "item_id": "…"}
{"id": 1, "result": {"username": "example-user", "password": "…"}}
{"id": 1, "error": "locked"}
```

| `type` | fields | `result` |
|---|---|---|
| `status` | | `{"locked": bool, "version": "0.2.0"}` |
| `list_logins` | `url` | `[{"item_id", "title", "username"}]` for that page only |
| `get_login` | `url`, `item_id` | `{"username", "password"}`, after matching the page again |
| `generate` | `url`, `max_length`? | `{"password"}`, already kept in the generator history |
| `check_login` | `url`, `username`, `password` | `{"state": "new"}`, `{"state": "same"}` or `{"state": "changed", "item_id", "title", "username"}` |
| `save_login` | `url`, `username`, `password`, `item_id`? | `{"item_id"}` |
| `lock` | | `{"ok": true}` |

**`generate`** uses the generator's default options ([CRYPTO.md](CRYPTO.md#password-generator)), shortened to `max_length`. Before it answers, the app stores the password as a `generated` item with the page's site and the time, and deletes all but the 50 newest of those. So it survives a signup that fails, and it needs an unlocked vault.

**`check_login`** compares what was submitted with the page's saved logins. Usernames compare without ASCII case or surrounding spaces. It is `same` if a login with that username, or with none, has that password. It is `changed` if a login has that username and another password, or, where none has that username, has no username. Logins saved for the page's own host come before those of the site's other hosts, and the most recently updated of those wins. Else it is `new`. With an empty `username` (a form that only changes a password), any login with that password is `same`, and `changed` needs exactly one login (of the host if it has any, else of the site). It tells a caller nothing that `get_login` wouldn't.

**`save_login`** adds a login titled with the page's host, or, with `item_id`, gives that login the new password (the old one stays in its history) and the username if it had none. The item must match the page, else `not_found`. The app saves without asking: the user's confirmation is the prompt in the browser.

`url` is the address of the **frame that will be filled** (`sender.origin` in the background script), never a value from a content script. An iframe login therefore matches the frame's site, not the tab's, because the frame's site receives the password. Matching is defined in [ORIGIN.md](ORIGIN.md).

The popup has no sending frame. For its `list_logins`, the background script reads the active tab's address from the browser and sends only its origin, then asks again for each frame of another origin that has a login form. [FILL.md](FILL.md) describes the whole flow.

## Errors

| `error` | Meaning |
|---|---|
| `locked` | The vault is locked. The extension shows "Unlock Sarout". |
| `refused_page` | The page can't be filled (for example `http` on the internet). |
| `not_found` | No such login for this page. The same answer for a missing item and for one that belongs to another site, so a caller learns nothing about other sites. |
| `bad_request` | Not a request object, or a field is missing or has the wrong type. `id` is `null` if it couldn't be read. |
| `unknown_type` | |
| `too_large` | The response would exceed the limit. |
| `internal` | Reading the vault failed. Details are never sent. |
| `app_unavailable` | Sent by the **host**, with no `id`: the app isn't running, or the pipe isn't served by the app. The next request tries again. |

## Pipe

`\\.\pipe\sarout-<user SID>`, byte mode, local clients only.

Three checks, all failing closed:

1. **ACL.** The pipe's DACL grants access to the current user's SID and nobody else.
2. **The app checks the client.** The process at the other end (`GetNamedPipeClientProcessId` → `QueryFullProcessImageNameW`) must be `sarout-host.exe` in the app's own folder.
3. **The host checks the server.** The serving process must be `sarout-desktop.exe` in the host's own folder. Pipe names are shared by the whole machine, so without this another user could create the pipe before the app does and receive what the browser sends.

The app creates the pipe with "first instance" set, so it fails rather than join a pipe somebody else owns. The host connects with identification-level impersonation only.

### What this does not stop

Any program running as the same user can start the real `sarout-host.exe` and write to its stdin, so the client path check is a filter, not a boundary. Such malware is outside the threat model ([PLAN.md section 2](PLAN.md#2-threat-model)). Which extensions may start the host is set by the browser's native messaging manifest.

## Registration

The browser finds the host through a per-user registry key that names a manifest file. The manifests are in `installer/` and are installed next to `sarout-host.exe`; the installer (`installer/hooks.nsh`) writes the keys and the uninstaller removes them.

| Browser | Key under `HKCU\Software` | Only extension allowed |
|---|---|---|
| Chrome | `Google\Chrome\NativeMessagingHosts\com.sarout.host` | the ID of `CHROME_KEY` in `apps/extension/identity.ts` |
| Firefox | `Mozilla\NativeMessagingHosts\com.sarout.host` | `FIREFOX_ID` in the same file |

`CHROME_KEY` is a public key, and it gives builds loaded from disk a fixed ID. The private half is not in the repository: whoever holds it can sign a packaged extension that the host accepts. For the Chrome Web Store, check first whether it accepts a manifest with `key` (it may have to be left out of the uploaded package), and add the ID it assigns to `allowed_origins`.
