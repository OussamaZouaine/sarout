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

Not buildable yet: the workspace is being set up.

## License

MIT
