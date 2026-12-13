# Contributing

## Sign-off (DCO)

Every commit must be signed off under the [Developer Certificate of Origin](https://developercertificate.org/):

```sh
git commit -s
```

This adds a `Signed-off-by:` line certifying that you wrote the change or have the right to submit it under the project's license.

## Every change

- Comes with tests, and updates the docs it affects.
- Passes the same checks as CI:
  ```sh
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  cargo deny check
  pnpm lint
  pnpm test
  ```
- Uses a Conventional Commit message, e.g. `feat(core): add item tombstones`.
- New Rust dependencies must pass `cargo deny` (permissive licenses, no known advisories).

## Crypto changes

Crypto changes start in `docs/CRYPTO.md`: change the spec first, then the code. Never implement crypto primitives; compose audited crates.

## Test data

The repository is public. Never commit a real vault, Secret Key, `.env` file, signing key, or fixtures made from real data. Use generated data with obviously fake values.
