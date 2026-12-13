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

## Building

Sarout doesn't do anything yet: this is the empty workspace. The build plan is in [docs/PLAN.md](docs/PLAN.md).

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
```

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md). Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## Maintainer notes

GitHub settings, set by hand:
- Secret scanning with push protection
- Dependabot alerts and security updates
- Private vulnerability reporting
- Branch protection on `main`: require pull requests and passing CI

## License

[MIT](LICENSE)

The passphrase generator bundles the [EFF large wordlist](https://www.eff.org/dice) (`crates/sarout-core/data/eff_large_wordlist.txt`) by the Electronic Frontier Foundation, licensed under [CC BY 3.0 US](https://creativecommons.org/licenses/by/3.0/us/).
