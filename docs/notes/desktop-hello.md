# Windows Hello

Optional second step at unlock: password, then Hello. Format and rules: `docs/CRYPTO.md`, "Windows Hello".

- Core: `hello.rs` (file format, `Signer` trait, WinRT calls) and `DpapiKeyStore` (`state`, `set_hello`). The CLI gets the prompt through `load`, with no code of its own.
- `state()` never prompts; `load()` does. Screens and startup checks must use `state()`.
- Commands that ask Hello anything are `async` + `spawn_blocking`: waiting on the main thread can deadlock.
- Windows often opens the prompt behind the app, so `hello.rs` brings the "Credential Dialog Xaml Host" window forward.
- Recovery with the Emergency Kit replaces a Hello-locked key and leaves Hello off. The old credential stays behind, unused.
- A change is prepared (prompts) outside the session lock and committed under it: a lock in between cancels it and deletes the new credential.
- A lost Hello key must not block restoring or creating a vault (`session::restore`, `session::create`).
- Manual QA needs a person at the PC: enabling prompts twice, unlocking once. Credential names are random, so a test vault (temp `APPDATA`) can't touch the real one.

Not built: unlocking with Hello alone (no password), hardware security keys.
