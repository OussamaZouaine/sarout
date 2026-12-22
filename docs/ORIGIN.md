# Sarout origin matching spec

This decides which saved logins a page may see. It runs in the Rust core (`crates/sarout-core/src/origin.rs`), never in the extension, and the page URL always comes from the browser (`sender.origin`, or the tab's address for the popup's list), never from a content script ([PLAN.md section 3](PLAN.md#3-security-rules-apply-in-every-phase), rules 5 and 6).

## Site

A URL's **site** is its registrable domain (eTLD+1) under the Public Suffix List, including the list's private section, so `alice.github.io` and `bob.github.io` are different sites while `login.example.co.uk` and `example.co.uk` are the same.

- Hosts are parsed by the WHATWG URL rules (`url` crate): lowercased, IDN converted to punycode, IPv4 forms normalized. A look-alike domain such as `gіthub.com` (Cyrillic `і`) becomes a different punycode site and never matches `github.com`.
- One trailing dot is dropped (`example.com.` is `example.com`). A host with any other empty label (`evil..com`, `example.com..`) has no site: the PSL lookup would otherwise return just the suffix (`.com`), which many hosts share.
- An IP address is its own site (`192.168.1.1`, `[::1]`), compared exactly.
- `localhost` is its own site.
- A host that is itself a public suffix (`github.io`, `co.uk`) or a single label other than `localhost` (`intranet`) has no site and matches nothing.
- Ports, paths, queries, fragments and user info are ignored (`https://github.com@evil.com` is `evil.com`).

## Page URL

The page must be `https`. With the dev policy (debug builds of the desktop app), `http` is also allowed when the host is loopback (`localhost`, `127.0.0.1`, `[::1]`). Anything else (`http` on the internet, `file:`, `data:`, extension pages) is refused with an error, so nothing is listed or filled.

In an iframe, the page is the **frame**, not the top tab: the frame's site receives the password. A login saved for `github.com` is offered in a `github.com` frame on any tab, and a `github.com` tab's login is never offered to a frame from another site.

## Saved URLs

Saved URLs are what the user typed. One without a scheme gets `https://` in front (`github.com`). If it then has user info, it was really another scheme written without `//` (`mailto:a@github.com`), and it matches nothing. Only `http` and `https` saved URLs count; the page check above already decides whether filling over `http` is allowed. A saved URL that doesn't parse or has no site matches nothing.

## Matching

A login matches a page when any of its saved URLs has the same site as the page. `get_login` checks the match again before returning a password.
