# Sarout

> ⚠️ Sarout is an early, unaudited project. Do not store real passwords in it yet.

Sarout (ساروت, "key" in Moroccan Darija) is a local-first password manager for Windows. A Rust + Tauri desktop app holds an encrypted vault, and one browser extension autofills logins and generates passwords in Chrome and Firefox through native messaging. The extension and its native host never hold the vault key.

## Threat model

**Sarout protects against:**
- a stolen laptop or a copied `vault.db`
- malicious websites and look-alike phishing domains
- other browser extensions and web pages reading credentials
- a compromised extension or native host process: neither ever holds the vault key

**Sarout does not protect against:**
- malware running as the same Windows user while the vault is unlocked

## Install

Preview installers are on the [Releases](https://github.com/OussamaZouaine/sarout/releases) page. They are not code-signed, so Windows SmartScreen warns before running them; compare the file with `SHA256SUMS.txt` first (`Get-FileHash <file>` in PowerShell).

For the browser: install the Sarout add-on from Firefox Add-ons (Firefox and Zen; once it is listed), or unpack the release's `chrome.zip` into a folder that stays and load it in `chrome://extensions` → Developer mode → Load unpacked.

## Backup

Settings → Save a backup writes an encrypted copy of your vault. To restore it, choose "Restore from a backup" on the first screen of a PC without a vault. You need your Secret Key (emergency kit) and the master password you had when you made the backup.

## Building

So far Sarout has its core library, a development CLI, the desktop app and the browser extension, which fills and saves logins and generates passwords. The build plan is in [docs/PLAN.md](docs/PLAN.md).

Requirements (Windows):
- Rust stable, with the MSVC toolchain
- Visual Studio Build Tools with the "Desktop development with C++" workload (MSVC linker and Windows SDK)
- Node.js LTS and pnpm (version pinned in `package.json`)

```sh
cargo build --workspace
cargo test --workspace
pnpm install
pnpm --filter sarout-extension build          # Chrome
pnpm --filter sarout-extension build:firefox  # Firefox
pnpm --filter sarout-desktop tauri build      # Windows installer, in target/release/bundle/nsis
```

The installer connects the browsers to the app. To use a debug build instead, run `powershell -ExecutionPolicy Bypass -File installer/register-dev.ps1` after `cargo build --workspace`; `-Undo` gives the browsers back to the installed app.

### Development CLI

The `sarout` CLI keeps the vault in `%APPDATA%\Sarout\vault.db` (`--vault PATH` to change it) and the Secret Key next to it, protected with DPAPI. There is no session: every command asks for the master password. Build it in release mode, because Argon2 is slow in debug builds.

```sh
cargo build --release -p sarout-cli
target/release/sarout init                        # prints your Secret Key (emergency kit)
target/release/sarout add --title Example --username me --url example.com
target/release/sarout list
target/release/sarout get <id> --show
target/release/sarout gen --passphrase
```

Scripts pass secrets with `--password-stdin`: one per line, in the order they're asked for (the master password first). Run `sarout help` for every command.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## Maintainer notes

Releasing, including the Firefox Add-ons listing: [docs/notes/release.md](docs/notes/release.md).

GitHub settings, set by hand:
- Secret scanning with push protection
- Dependabot alerts and security updates
- Private vulnerability reporting
- Branch protection on `main`: require pull requests and passing CI

## License

[MIT](LICENSE)

The passphrase generator bundles the [EFF large wordlist](https://www.eff.org/dice) (`crates/sarout-core/data/eff_large_wordlist.txt`) by the Electronic Frontier Foundation, licensed under [CC BY 3.0 US](https://creativecommons.org/licenses/by/3.0/us/).
