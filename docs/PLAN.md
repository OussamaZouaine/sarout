# Sarout — build plan

Sarout (ساروت, "key" in Moroccan Darija) is a local-first password manager for Windows. A Rust + Tauri desktop app holds an encrypted vault, and one browser extension autofills logins and generates passwords in Chrome and Firefox through native messaging.

This file is the plan for building it. Work through the phases in order. Each phase ends with acceptance criteria. Don't start the next phase until those pass.

---

## 1. Decisions already made

| Topic | Decision |
|---|---|
| Platform | Windows first (desktop). Phone later. |
| Browsers | Chrome and Firefox, one extension codebase |
| Core language | Rust (Cargo workspace) |
| Desktop shell | Tauri v2 + React + TypeScript |
| Extension | TypeScript + WXT (Manifest V3), vanilla TS in content scripts (no React there) |
| Browser ↔ app bridge | Native Messaging → small Rust host `.exe` → Windows named pipe → desktop app |
| Storage | SQLite (`rusqlite`, bundled) with per-item encryption |
| KDF | Argon2id → HKDF-SHA256 mixed with a 128-bit Secret Key |
| Symmetric cipher | XChaCha20-Poly1305, 256-bit keys everywhere (never AES-128) |
| Post-quantum | Symmetric layer is already quantum-safe. Any future public-key crypto (sync, device pairing, sharing) uses hybrid X25519 + ML-KEM-768 (`libcrux-ml-kem`). |
| Crypto agility | Every wrapped key and item records a `suite` id so algorithms can change later |
| Sync | Not built now, but the format is sync-ready from day one (UUIDs, revisions, tombstones) |
| Source | Public GitHub repo, MIT license for now (may move to GPL-3.0 later for future versions). Contributions use DCO sign-off (`git commit -s`) so relicensing stays simple. |

## 2. Threat model

**Sarout protects against:**
- a stolen laptop or a copied `vault.db` (and, later, a copy held by a sync provider)
- malicious websites and look-alike phishing domains
- other browser extensions and web pages reading credentials
- the extension or host process being compromised: neither ever holds the vault key

**Sarout does NOT protect against:**
- malware running as the same Windows user while the vault is unlocked. Say this in the README.

## 3. Security rules (apply in every phase)

1. **Never implement crypto primitives.** Use audited crates only and compose standard constructions.
2. **Never log secrets:** no passwords, keys, item plaintext or Secret Key in logs, errors, panics or `Debug` output. Wrap secrets in `secrecy::SecretBox` / `Zeroizing`.
3. **Zeroize** keys and decrypted items on lock, on drop and on app exit.
4. **All randomness from the OS CSPRNG** (`rand::rngs::OsRng` / `getrandom`). Use a fresh 24-byte nonce for every encryption.
5. **The extension never gets the vault key**, and never gets passwords for any origin except the tab's own.
6. **Origin comes from the browser** (`sender.tab.url` / `sender.origin` in the background script), never from content-script messages. Matching uses eTLD+1 via the Public Suffix List and happens in the Rust core.
7. **No autofill without a user gesture.** Never fill hidden or invisible fields.
8. **Fail closed:** any decryption or authentication error = refuse. Don't fall back.
9. **No localhost HTTP/WebSocket servers.**
10. **The repo is public:** never commit a real vault, Secret Key, `.env`, signing key or fixtures made from real data. Test fixtures use generated data with obviously fake values.

## 4. Repository layout

```
sarout/
├─ Cargo.toml                  # workspace
├─ crates/
│  ├─ sarout-core/             # crypto, vault model, storage, generator, origin matching
│  ├─ sarout-cli/              # dev/test CLI on top of core
│  └─ sarout-host/             # native messaging host .exe (stdio <-> named pipe)
├─ apps/
│  ├─ desktop/                 # Tauri v2 app (src-tauri depends on sarout-core) + React UI
│  └─ extension/               # WXT extension, builds for chrome + firefox
├─ installer/                  # registry + manifest setup scripts
├─ .github/
│  ├─ workflows/ci.yml         # fmt, clippy, tests, audit on windows-latest
│  └─ dependabot.yml
├─ LICENSE                     # MIT
├─ README.md                   # starts with the "not audited" warning
├─ SECURITY.md                 # private vulnerability reporting
├─ CONTRIBUTING.md             # DCO sign-off, test + doc rules
├─ deny.toml                   # cargo-deny: licenses, advisories, bans
└─ docs/
   ├─ PLAN.md                  # this file
   ├─ CRYPTO.md                # spec below, kept in sync with code
   └─ PROTOCOL.md              # host message protocol
```

### Rust crates to use

- Crypto: `argon2`, `chacha20poly1305` (XChaCha20Poly1305), `hkdf`, `sha2`
- Secrets: `zeroize`, `secrecy`; randomness: `rand` (OsRng)
- Storage and data: `rusqlite` (feature `bundled`), `serde`, `serde_json`, `uuid` (v4), `thiserror`
- Windows: `windows` crate (DPAPI `CryptProtectData`/`CryptUnprotectData`, `GetNamedPipeClientProcessId`), `tokio` named pipes
- Origin matching: `psl` or `publicsuffix`, plus `url`
- Later (sync/pairing only): `libcrux-ml-kem`, `x25519-dalek`

---

## 5. Crypto spec (CRYPTO.md)

### Suite 1

`suite = 1` means Argon2id + HKDF-SHA256 + XChaCha20-Poly1305.

### Byte encoding

AAD and HKDF inputs are concatenations (`||`) of fixed-width fields, so no input can be parsed two ways:
- labels such as `"sarout/item/v1"`: their ASCII bytes, no terminator (each label is a constant)
- `suite`: u16 little-endian (2 bytes)
- `revision`: u64 little-endian (8 bytes)
- UUIDs: the 16 raw bytes in RFC 9562 order, never the 36-character string

### Account setup

1. Generate `secret_key` = 16 random bytes. Show it to the user in an emergency kit (text now, QR code later) as `SR1-` + 30 Crockford base32 characters in groups of 5: 26 characters encode the key, the last 4 are a checksum (the first 20 bits of SHA-256(`secret_key`)) so a typo is caught on entry. Example: `SR1-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX`. Input is case-insensitive and ignores dashes and spaces.
2. Store `secret_key` in `%APPDATA%\Sarout\secret.key`, protected with DPAPI (current user scope). Store its public id in `meta.secret_key_id`:
   ```
   secret_key_id = hex(HKDF-SHA256(ikm = secret_key, salt = none,
                                   info = "sarout/secret-key-id/v1", len = 8))
   ```
   On unlock, a mismatch returns `WrongSecretKey` before running Argon2. This reveals nothing useful: the key has 128 bits.
3. Generate `kdf_salt` = 16 random bytes.
4. Derive the key-encryption key (KEK):
   ```
   pw_key = Argon2id(password = master_password (UTF-8, NFKC normalized),
                     salt = kdf_salt, m = 262144 KiB, t = 3, p = 4, len = 32)
   kek    = HKDF-SHA256(ikm = pw_key || secret_key, salt = kdf_salt,
                        info = "sarout/kek/v1", len = 32)
   ```
   These parameters are fixed defaults, not calibrated at runtime: a slow machine at setup time must not weaken the vault. Phase 1 benchmarks unlock on the dev machine; if it falls far outside ~0.5–1 s, change the defaults here first. The parameters are stored in `meta` so they can be raised later. They are not authenticated, but tampering with them only yields a wrong KEK, so unlock fails closed.
5. Create the default vault: `vault_key` = 32 random bytes.
6. Wrap the vault key:
   ```
   wrapped_vault_key = XChaCha20-Poly1305(kek, nonce, vault_key,
                       aad = "sarout/vault-key/v1" || suite || vault_id)
   ```
7. Encrypt the vault name with that vault's own key, so a vault carries its name with it if it is shared later:
   ```
   name_ct = XChaCha20-Poly1305(vault_key, nonce, name (UTF-8),
             aad = "sarout/vault-name/v1" || suite || vault_id)
   ```
8. Zeroize `pw_key`, `kek` and the plaintext `vault_key` (except the in-memory unlocked copy).

### Unlock

Re-derive the KEK and unwrap every vault key. If authentication fails, the password or Secret Key is wrong: return `WrongCredentials`. Don't store a separate password verifier.

### Item encryption

```
item_ct = XChaCha20-Poly1305(vault_key, nonce = 24 random bytes,
          plaintext = item JSON (UTF-8),
          aad = "sarout/item/v1" || suite || vault_id || item_id || revision)
```

`revision` is in the AAD so the plaintext revision can't be changed without breaking decryption. That matters for sync: merge picks the higher revision, so a forged revision on an old ciphertext would otherwise win.

**Known limit (rollback):** whoever can write `vault.db` can still put back a whole old row (old revision with its old ciphertext), or mark an item deleted. Locally that needs write access to the user's files, which the threat model already excludes. Before sync ships (Phase 5), add an authenticated vault manifest (item ids, revisions and tombstones, under the vault key) that is checked on unlock.

### Changing the master password

Derive a new KEK with a new salt and re-wrap the vault keys only. Items are untouched. The new salt, the parameters and every re-wrapped key are written in one SQLite transaction, so a crash can't leave a mix of old and new.

### Upgrading the KDF

After a successful unlock, if the stored parameters are below the current defaults, re-derive and re-wrap, in one transaction as above.

---

## 6. Vault schema

```sql
CREATE TABLE meta (
  id               INTEGER PRIMARY KEY CHECK (id = 1),
  format_version   INTEGER NOT NULL,          -- 1
  suite            INTEGER NOT NULL,          -- 1
  kdf_salt         BLOB    NOT NULL,
  kdf_mem_kib      INTEGER NOT NULL,
  kdf_iterations   INTEGER NOT NULL,
  kdf_parallelism  INTEGER NOT NULL,
  secret_key_id    TEXT    NOT NULL,          -- public id/fingerprint, not the key
  created_at       INTEGER NOT NULL
);

CREATE TABLE vaults (
  id               TEXT PRIMARY KEY,          -- UUID v4
  suite            INTEGER NOT NULL,
  key_nonce        BLOB NOT NULL,
  wrapped_key      BLOB NOT NULL,
  name_nonce       BLOB NOT NULL,
  name_ct          BLOB NOT NULL,             -- encrypted vault name
  revision         INTEGER NOT NULL DEFAULT 1,
  updated_at       INTEGER NOT NULL,
  deleted          INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE items (
  id               TEXT PRIMARY KEY,          -- UUID v4
  vault_id         TEXT NOT NULL REFERENCES vaults(id),
  suite            INTEGER NOT NULL,
  revision         INTEGER NOT NULL DEFAULT 1,
  updated_at       INTEGER NOT NULL,          -- unix ms
  deleted          INTEGER NOT NULL DEFAULT 0, -- tombstone: ciphertext emptied
  nonce            BLOB,
  ciphertext       BLOB
);
```

**Rules:**
- Every edit bumps `revision` and `updated_at`.
- A delete sets `deleted = 1` and nulls `nonce`/`ciphertext`. Never `DELETE` rows.
- Only ids, revisions, timestamps and the tombstone flag are plaintext.

**Item plaintext JSON:**
```json
{
  "type": "login",
  "title": "GitHub",
  "urls": ["https://github.com"],
  "username": "example-user",
  "password": "…",
  "totp": null,
  "notes": "",
  "password_history": [{ "password": "…", "changed_at": 0 }],
  "created_at": 0
}
```
Types for v1: `login`, `note`. Later: `card`, `identity`.

---

## 7. Native messaging protocol (PROTOCOL.md)

**Framing:** browser ↔ host uses a 4-byte little-endian length prefix followed by UTF-8 JSON. Messages from the host to the browser must stay under 1 MB. The host ↔ desktop link uses the same framing over the named pipe `\\.\pipe\sarout-<user SID>`.

**Pipe security:**
- The ACL allows only the current user.
- The desktop app checks that the client process path is the installed `sarout-host.exe` (`GetNamedPipeClientProcessId` → `QueryFullProcessImageNameW`).

**Requests** (extension → app; the host only forwards):

| type | payload | response |
|---|---|---|
| `status` | – | `{locked: bool, version}` |
| `list_logins` | `{url}` | `[{item_id, title, username}]` for that origin only |
| `get_login` | `{url, item_id}` | `{username, password}` only if the item matches the origin again |
| `save_login` | `{url, username, password, item_id?}` | `{item_id}` (asks the user in the desktop UI first) |
| `generate` | `{length?, classes?, passphrase?, max_length?}` | `{password}` |
| `lock` | – | `{ok}` |

Every request carries an `id`; responses echo it. If the vault is locked, the response is `{error: "locked"}` and the extension shows "Unlock Sarout". `url` is always filled in by the background script from the sender tab.

**Windows registration** (`installer/`):
- Chrome: `HKCU\Software\Google\Chrome\NativeMessagingHosts\com.sarout.host` → manifest with `allowed_origins: ["chrome-extension://<id>/"]`
- Firefox: `HKCU\Software\Mozilla\NativeMessagingHosts\com.sarout.host` → manifest with `allowed_extensions: ["<gecko id>"]`

---

## 8. Phases

### Phase 0 — Public repo setup

**Tasks**
- Create the Cargo workspace and the empty crates/apps from the layout above.
- `LICENSE`: MIT, copyright "Oussama" and the year.
- `README.md` opens with:
  > ⚠️ Sarout is an early, unaudited project. Do not store real passwords in it yet.

  Then add a one-paragraph description, the threat model summary (section 2), and the build steps.
- `SECURITY.md`: report vulnerabilities through GitHub private vulnerability reporting, not public issues. Supported versions: latest `main` only.
- `CONTRIBUTING.md`: DCO sign-off required (`git commit -s`), tests and docs updated with every change, crypto changes start in `docs/CRYPTO.md`.
- `.gitignore` covers `target/`, `node_modules/`, `*.db`, `*.db-*`, `secret.key`, `*.sarout`, `.env*`, and build output.
- GitHub settings (do by hand, list them in the README's maintainer notes):
  - secret scanning with push protection
  - Dependabot alerts and updates
  - private vulnerability reporting
  - branch protection on `main` (require CI and PRs)
- CI (`.github/workflows/ci.yml`, `windows-latest`):
  - `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test`
  - `cargo deny check` (advisories, licenses compatible with MIT, banned crates)
  - extension: `pnpm install --frozen-lockfile`, lint, test

**Acceptance**
- CI is green on an empty workspace.
- Committing a file named `secret.key` or `vault.db` is ignored by git.
- The README warning is the first thing on the repo page.

### Phase 1 — `sarout-core` + `sarout-cli`

**Tasks**
- Implement the crypto spec, vault schema, item CRUD and tombstones.
- Unlock/lock with zeroize; Secret Key generation and DPAPI storage (behind a `SecretKeyStore` trait so tests can use an in-memory store).
- Password generator:
  - random characters (length, upper/lower/digits/symbols, exclude look-alikes)
  - passphrases (EFF large wordlist, bundled)
  - rejection sampling so there's no modulo bias
  - respects `max_length`
- Origin matching: URL → eTLD+1 (PSL); only `https` (and `http://localhost` in dev builds) matches.
- CLI commands: `init`, `unlock` (interactive), `add`, `list`, `get`, `edit`, `rm`, `gen`, `passwd`.
  - No session: each command is its own process and asks for the master password again. A session would need a background process holding keys. `unlock` only checks the credentials.
  - Tests and scripts pass the password with `--password-stdin`, never an argument or an environment variable.

**Acceptance**
- Round-trip tests: create → add → lock → unlock → read gives identical items.
- Wrong password, wrong Secret Key, a tampered ciphertext, a swapped item row, an edited `revision` or a swapped vault key each fail with an error, never garbage.
- A Secret Key typed with one wrong character is rejected by the checksum.
- Nonces are unique across 100k encryptions (test).
- Generator distribution test (chi-square on character frequency).
- `cargo clippy -D warnings` and `cargo test` pass. No secret appears in any `Debug` output (test with a sentinel string).

### Phase 2 — Tauri desktop app

**Tasks**
- Onboarding: create account → show the emergency kit (Secret Key) → confirm saved.
- Unlock screen, item list with search, item detail/edit, generator panel.
- Auto-lock: idle timeout (default 10 min), on Windows lock/sleep, on app close.
- Clipboard copy with auto-clear after 30 s (only if the clipboard still holds our value).
- System tray: lock state, "Lock now", open.
- Tauri commands call `sarout-core` directly; the frontend never sees the vault key, only item data it displays.

**Acceptance**
- Full flow works on Windows 11.
- After lock, a memory dump scan for a sentinel password finds nothing (best effort; document the result).
- The UI never gets the vault key or the KEK through any command.

### Phase 3 — Native host + extension (fill logins)

**Tasks**
- `sarout-host.exe`: stdio framing ↔ named pipe forwarding, no state, no keys.
- Desktop IPC server with the pipe ACL and client-path check.
- Installer script that writes the Chrome and Firefox registry keys and manifests.
- WXT extension:
  - background script: gets the origin from `sender`, talks to the native host
  - popup: shows logins for the current tab, with a fill button
  - content script: fills username/password into detected fields on click

**Acceptance**
- Fills logins on github.com, google.com (multi-step), and a site with an iframe login, in both Chrome and Firefox.
- A login saved for `github.com` is not offered on `github.com.evil.example` or `evil-github.com`.
- If a content script sends a fake origin, it's ignored (test).
- With the app locked, the extension shows "Unlock Sarout" and never errors silently.

### Phase 4 — Inline menu, save prompts, generate in signup forms

**Tasks**
- Field detection:
  - `autocomplete` (`username`, `current-password`, `new-password`), then `type=password`, then heuristics on name/id/label/placeholder
  - shadow DOM, `all_frames`, and `MutationObserver` for single-page apps
- Inline menu: an extension-origin iframe in a closed shadow root, opened only on focus/click.
- Signup detection (a `new-password` field or a confirm field):
  - offer to generate a password
  - save it to the vault before the form submits
  - keep it in the generator history
- Save/update prompt after a login form is submitted.

**Acceptance**
- A test page with hidden fields gets no fill.
- A page script can't read the inline menu's contents.
- A generated password survives a failed signup (it's still in the history).

### Phase 5 — Later (do not start yet)

- Windows Hello quick unlock: a Hello-gated copy of the vault key in Credential Manager; master password required after reboot.
- TOTP codes, CSV import (Chrome/Firefox/Bitwarden), encrypted export.
- Sync and phone:
  - sync engine merges by `revision`, last-writer-wins, and keeps the losing version in history
  - device pairing over a QR code with hybrid X25519 + ML-KEM-768
  - phone app reuses `sarout-core` through FFI

---

## 9. Conventions for working in this repo

- Work one phase at a time. Write tests before or with each feature.
- Keep `docs/CRYPTO.md` and `docs/PROTOCOL.md` in sync with the code. A crypto change starts with a doc change.
- `cargo fmt`, `cargo clippy -D warnings`, `cargo test`, and `pnpm lint` / `pnpm test` in apps must pass before a phase is done.
- Small, focused commits. Conventional commit messages, signed off (`git commit -s`).
- New dependencies must pass `cargo deny` (MIT-compatible licenses, no known advisories). Prefer well-maintained, widely used crates.
- Everything is public: write commit messages, issues and code comments as if a stranger is reviewing your security.
- If something in this plan turns out to be wrong or unsafe, stop and flag it instead of working around it.

## 10. Open questions

- Phone app: React Native/Expo or native Kotlin?
- Sync transport: an encrypted file over OneDrive/Syncthing, or our own server?
