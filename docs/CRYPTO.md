# Sarout crypto spec

This is the source of truth for Sarout's cryptography. A crypto change starts here, then goes into code. The vault schema is in [PLAN.md section 6](PLAN.md#6-vault-schema), and the threat model in [PLAN.md section 2](PLAN.md#2-threat-model).

## Suite 1

`suite = 1` means Argon2id + HKDF-SHA256 + XChaCha20-Poly1305, with 256-bit keys.

Every encryption, including key wraps, uses a fresh 24-byte nonce from the OS CSPRNG, stored next to its ciphertext.

## Byte encoding

AAD and HKDF inputs are concatenations (`||`) of fixed-width fields, so no input can be parsed two ways:
- labels such as `"sarout/item/v1"`: their ASCII bytes, no terminator (each label is a constant)
- `suite`: u16 little-endian (2 bytes)
- `revision`: u64 little-endian (8 bytes)
- UUIDs: the 16 raw bytes in RFC 9562 order, never the 36-character string

## Account setup

1. Generate `secret_key` = 16 random bytes. Show it to the user in an emergency kit (text now, QR code later) as `SR1-` + 30 Crockford base32 characters in groups of 5:
   - the first 26 characters encode the 128 key bits, most significant bit first, followed by 2 zero bits
   - the last 4 characters are a checksum: the first 20 bits of SHA-256(`secret_key`), most significant bit first, so a typo is caught on entry

   Example: `SR1-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX-XXXXX`. Input is case-insensitive and ignores dashes and spaces. After the `SR1` prefix, it follows Crockford's decoding: `I` and `L` read as `1`, `O` as `0`; `U` is invalid. Input with the wrong prefix, the wrong length, non-zero padding bits or a wrong checksum is rejected.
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
                     salt = kdf_salt, m = 262144 KiB, t = 8, p = 4, len = 32)
   kek    = HKDF-SHA256(ikm = pw_key || secret_key, salt = kdf_salt,
                        info = "sarout/kek/v1", len = 32)
   ```
   These parameters are fixed defaults, not calibrated at runtime: a slow machine at setup time must not weaken the vault. The target is ~0.5–1 s per unlock; if a benchmark falls far outside it, change the defaults here first. Phase 1 measured t = 3 at ~0.21 s and t = 8 at ~0.51 s on the dev machine (release build, 4 threads), so t = 8 it is. Rerun: `cargo test -p sarout-core --release benchmark_default_kdf -- --ignored --nocapture`. The parameters are stored in `meta` so they can be raised later. They are not authenticated, but tampering with them only yields a wrong KEK, so unlock fails closed.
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

## Unlock

Re-derive the KEK and unwrap every vault key. If authentication fails, the password or Secret Key is wrong: return `WrongCredentials`. Don't store a separate password verifier.

## Backup and restore

A backup is a complete vault file (`VACUUM INTO`), so it holds the same ciphertext, wrapped keys and `meta` as the vault, and never the Secret Key. It opens with that Secret Key and the master password in use when it was made. Restoring puts a checked copy in place, only when no vault exists, and is refused if a stored Secret Key has another id. This changes no format.

## Recovery on a new device or account

Allowed only when `secret.key` is missing, DPAPI can't decrypt it (restored vault, another Windows account) or it is locked by [Windows Hello](#windows-hello-optional). The user types the kit string and the master password, and unlock runs as above. The key is stored only if the unlock succeeds and no lock arrived meanwhile. An existing `secret.key` is renamed to `secret.key.old` (never overwritten or deleted) right before the new one is stored. This changes no format.

## Windows Hello (optional)

Turning it on asks for a Windows Hello signature whenever the stored Secret Key is read. The vault format, the KDF and backups don't change. `secret.key` stays DPAPI-protected; only what DPAPI wraps changes, from the 16 raw bytes to:

```
"SRHELLO1" (8 bytes) || challenge (32 random bytes) || nonce (24) || ct (32)
signature  = KeyCredential.RequestSignAsync(challenge)    // RSA PKCS#1 v1.5, so repeatable
hello_key  = HKDF-SHA256(ikm = signature, salt = challenge, info = "sarout/hello/v1", len = 32)
ct         = XChaCha20-Poly1305(hello_key, nonce, secret_key, aad = "sarout/hello/v1")
```

The credential is per user and named `sarout-` + the first 8 challenge bytes in hex, so enabling it for one file never replaces another's key. Turning it off writes the plain form back and deletes the credential. Both rewrite the file through a temp file that replaces it.

A cancelled or failed prompt leaves the vault locked. If Hello is gone (PIN reset, TPM cleared) or the user chooses to, [recovery](#recovery-on-a-new-device-or-account) accepts the kit string and master password, moves the file aside and stores a plain key, so Hello is off afterwards.

It protects against someone who has the Windows account and the master password but not the user's face, finger or PIN. It does not stop malware running as the user while Sarout is in use (it can raise the same prompt), or someone who also has the Emergency Kit.

## Item encryption

```
item_ct = XChaCha20-Poly1305(vault_key, nonce = 24 random bytes,
          plaintext = item JSON (UTF-8),
          aad = "sarout/item/v1" || suite || vault_id || item_id || revision)
```

`revision` is in the AAD so the plaintext revision can't be changed without breaking decryption. That matters for sync: merge picks the higher revision, so a forged revision on an old ciphertext would otherwise win.

If an item or vault name fails to decrypt, return an error naming the item or vault id. Never return partial or unauthenticated plaintext, and never skip the row silently.

**Known limit (rollback):** whoever can write `vault.db` can still put back a whole old row (old revision with its old ciphertext), or mark an item deleted. Locally that needs write access to the user's files, which the threat model already excludes. Before sync ships (Phase 5), add an authenticated vault manifest (item ids, revisions and tombstones, under the vault key) that is checked on unlock.

## Changing the master password

Unlock with the current password, then derive a new KEK with a new salt and re-wrap the vault keys only. Items and the Secret Key are untouched, so a copy of the file made earlier still opens with the old password. The KDF parameters never go below the stored ones. The new salt, the parameters and every re-wrapped key are written in one SQLite transaction, so a crash can't leave a mix of old and new.

## Upgrading the KDF

After a successful unlock, if the stored parameters are below the current defaults, re-derive and re-wrap, in one transaction as above.

## Password generator

Every choice is a uniform index drawn from the OS CSPRNG with rejection sampling: draw a u32 `x`, accept it only if `x < floor(2^32 / n) * n`, and use `x mod n`. Plain `x mod n` would favour the first values (modulo bias).

**Characters** (default 20; allowed 4–256):
- classes: upper `A–Z`, lower `a–z`, digits `0–9`, symbols `!#$%&*+-.:=?@^_~` (no quotes, backslash, backtick, space or angle brackets, which some sites and shells reject)
- excluding look-alikes (on by default) removes `0 O 1 l I`
- each character is drawn from the union of the selected classes. A password that misses a selected class is thrown away and drawn again, so the result is uniform over the passwords that contain every class.

**Passphrases** (default 5 words; allowed 3–20): words from the [EFF large wordlist](https://www.eff.org/dice) (7,776 words, about 12.9 bits each), joined by a separator (default `-`; ASCII punctuation or space), optionally capitalized.

**`max_length`** (the field's `maxlength`): a character password is shortened to it, but a `max_length` below 4 is an error. A passphrase longer than it is thrown away and drawn again, so the result is uniform over the passphrases that fit. If the shortest possible passphrase can't fit, or nothing fits after 10,000 draws, generation fails instead of returning something weaker than asked.

The output is ASCII, so its length is the same in bytes, characters and UTF-16 units (what HTML `maxlength` counts).
