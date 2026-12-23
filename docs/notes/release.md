# Releasing

1. Set `version` in the root `Cargo.toml` (the extension takes it from there), run `cargo update --workspace`, merge.
2. Push a `v<version>` tag on `main`. The Release workflow drafts a pre-release with the installer, `sarout-<version>-chrome.zip`, `-firefox.zip`, `-source.zip` and `SHA256SUMS.txt`.
3. Check the draft, publish it.
4. Submit the Firefox add-on (below).

## Firefox Add-ons (addons.mozilla.org, listed)

At <https://addons.mozilla.org/developers/addon/submit/distribution>: "On this site", upload `sarout-<version>-firefox.zip`. It asks whether the code is minified: yes, upload `sarout-<version>-source.zip`. A later version goes to the same add-on with "Upload New Version". The linter's two warnings about `data_collection_permissions` on Firefox before 140 are expected.

Listing text:

- **Name:** Sarout
- **Summary:** Fill and save logins and generate passwords from your local Sarout vault. Needs the Sarout app for Windows. Early, unaudited preview.
- **Categories:** Privacy & Security
- **License:** MIT
- **Homepage and support:** <https://github.com/OussamaZouaine/sarout>, support through its Issues page
- **Privacy policy:** not required (the add-on collects nothing and sends nothing over the network)
- **Description:**

```
Sarout is a local-first password manager for Windows. Your vault stays on your PC, encrypted; there is no account and no server.

This add-on needs the Sarout desktop app (Windows only): https://github.com/OussamaZouaine/sarout/releases

- Pick a login from a menu under the sign-in field, or from the toolbar button
- Generate a strong password when you sign up
- Save or update a login after you submit it

The add-on never holds your vault key. It talks only to the Sarout app on your computer, and sends nothing over the network.

Early, unaudited preview: do not store real passwords in it yet.
```

- **Notes to reviewer:**

```
Requires the Sarout desktop app on Windows (installer on the GitHub releases page above); the add-on talks to it through native messaging (com.sarout.host). Create a vault in the app, keep it unlocked, then visit any https login or signup page.

"Access your data for all https sites" is needed to offer logins under sign-in fields and to see a submitted login so it can be saved. A page gets a login only after the user picks it.

Build from the source archive (Node.js LTS, pnpm 11):
  pnpm install --frozen-lockfile
  pnpm --filter sarout-extension zip:firefox
The result is apps/extension/.output/sarout-<version>-firefox.zip.
```

## Chrome

Not in the Web Store yet: unpack the chrome zip into a folder that stays, then `chrome://extensions` → Developer mode → Load unpacked. The manifest's `key` keeps the ID the installer allows; the store will not accept that field.
