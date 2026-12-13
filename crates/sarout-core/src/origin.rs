//! Origin matching, as specified in docs/ORIGIN.md.

use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

use crate::error::{Error, Result};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PagePolicy {
    pub allow_http_loopback: bool,
}

impl PagePolicy {
    pub const RELEASE: Self = Self {
        allow_http_loopback: false,
    };
    pub const DEV: Self = Self {
        allow_http_loopback: true,
    };
}

/// A registrable domain (eTLD+1), an IP address or `localhost`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Site(String);

impl Site {
    /// `url` must come from the browser (`sender.tab.url` / `sender.origin`), never from a content script.
    pub fn from_page_url(url: &str, policy: PagePolicy) -> Result<Self> {
        let url = Url::parse(url).map_err(|_| Error::UnsupportedPage("not a valid URL"))?;
        let host = url
            .host()
            .ok_or(Error::UnsupportedPage("the address has no host"))?;
        match url.scheme() {
            "https" => {}
            "http" if policy.allow_http_loopback && is_loopback(&host) => {}
            _ => return Err(Error::UnsupportedPage("Sarout only fills on https pages")),
        }
        site_of(host).ok_or(Error::UnsupportedPage(
            "the address has no registrable domain",
        ))
    }

    pub fn from_saved_url(url: &str) -> Option<Self> {
        let url = url.trim();
        let parsed = if has_scheme(url) {
            Url::parse(url).ok()?
        } else {
            let parsed = Url::parse(&format!("https://{url}")).ok()?;
            // `mailto:a@github.com` would otherwise parse as user info plus host `github.com`.
            if !parsed.username().is_empty() || parsed.password().is_some() {
                return None;
            }
            parsed
        };
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        site_of(parsed.host()?)
    }

    pub fn matches_any<S: AsRef<str>>(&self, saved_urls: &[S]) -> bool {
        saved_urls
            .iter()
            .any(|url| Self::from_saved_url(url.as_ref()).as_ref() == Some(self))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

// Only a `scheme://` at the very start counts: `?next=https://...` in a scheme-less URL is query.
fn has_scheme(url: &str) -> bool {
    url.split_once("://").is_some_and(|(scheme, _)| {
        let mut chars = scheme.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

fn is_loopback(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => domain.strip_suffix('.').unwrap_or(domain) == "localhost",
        Host::Ipv4(ip) => *ip == Ipv4Addr::LOCALHOST,
        Host::Ipv6(ip) => *ip == Ipv6Addr::LOCALHOST,
    }
}

fn site_of(host: Host<&str>) -> Option<Site> {
    let site = match host {
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => format!("[{ip}]"),
        Host::Domain(domain) => {
            let domain = domain.strip_suffix('.').unwrap_or(domain);
            // psl would treat the empty label as a name and return the bare suffix (`.com`).
            if domain.split('.').any(str::is_empty) {
                return None;
            }
            if domain == "localhost" {
                domain.to_owned()
            } else {
                // None when the host is itself a public suffix (`github.io`) or a single label.
                psl::domain_str(domain)?.to_owned()
            }
        }
    };
    Some(Site(site))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(url: &str) -> Site {
        Site::from_page_url(url, PagePolicy::RELEASE).unwrap()
    }

    fn refused(url: &str, policy: PagePolicy) -> bool {
        matches!(
            Site::from_page_url(url, policy),
            Err(Error::UnsupportedPage(_))
        )
    }

    #[test]
    fn subdomains_share_their_registrable_domain() {
        assert_eq!(
            page("https://login.example.co.uk/a?b#c").as_str(),
            "example.co.uk"
        );
        assert!(page("https://accounts.example.com").matches_any(&["example.com"]));
        assert!(page("https://example.com:8443/").matches_any(&["https://www.example.com/login"]));
    }

    #[test]
    fn private_suffixes_separate_sites() {
        let alice = page("https://alice.github.io/repo");
        assert_eq!(alice.as_str(), "alice.github.io");
        assert!(alice.matches_any(&["https://alice.github.io"]));
        assert!(!alice.matches_any(&["https://bob.github.io"]));
        assert!(!alice.matches_any(&["github.io"]));
    }

    #[test]
    fn public_suffixes_and_single_labels_have_no_site() {
        for url in [
            "https://github.io",
            "https://co.uk",
            "https://com",
            "https://intranet/",
        ] {
            assert!(refused(url, PagePolicy::RELEASE), "{url}");
        }
        assert_eq!(Site::from_saved_url("github.io"), None);
        assert_eq!(Site::from_saved_url("intranet"), None);
    }

    #[test]
    fn only_https_pages_are_allowed() {
        assert!(refused("http://example.com", PagePolicy::RELEASE));
        assert!(refused("http://example.com", PagePolicy::DEV));
        for url in [
            "file:///C:/Users/example-user/login.html",
            "data:text/html,<form></form>",
            "chrome-extension://abcdefghijklmnop/popup.html",
            "moz-extension://0b1c2d3e/popup.html",
            "about:blank",
            "ftp://example.com",
            "not a url",
            "",
        ] {
            assert!(refused(url, PagePolicy::DEV), "{url}");
        }
    }

    #[test]
    fn http_loopback_is_allowed_only_in_dev() {
        for url in [
            "http://localhost:3000/",
            "http://127.0.0.1:8080",
            "http://[::1]/",
        ] {
            assert!(refused(url, PagePolicy::RELEASE), "{url}");
            assert!(Site::from_page_url(url, PagePolicy::DEV).is_ok(), "{url}");
        }
        assert!(refused("http://127.0.0.2", PagePolicy::DEV));
        assert!(refused("http://app.localhost", PagePolicy::DEV));
        let local = Site::from_page_url("http://localhost:3000", PagePolicy::DEV).unwrap();
        assert!(local.matches_any(&["http://localhost:5173"]));
        assert!(page("https://localhost").matches_any(&["localhost"]));
    }

    #[test]
    fn user_info_and_suffix_tricks_do_not_match() {
        let evil = page("https://github.com@evil.com/login");
        assert_eq!(evil.as_str(), "evil.com");
        assert!(!evil.matches_any(&["github.com"]));
        assert!(!page("https://github.com.evil.com").matches_any(&["github.com"]));
        assert!(!page("https://evilgithub.com").matches_any(&["github.com"]));
    }

    #[test]
    fn lookalike_domains_do_not_match() {
        // Cyrillic `і` (U+0456) in place of the Latin `i`.
        let lookalike = page("https://g\u{0456}thub.com");
        assert!(lookalike.as_str().starts_with("xn--"));
        assert!(!lookalike.matches_any(&["github.com"]));
    }

    #[test]
    fn unicode_and_punycode_forms_match() {
        assert!(page("https://www.xn--mnchen-3ya.de").matches_any(&["münchen.de"]));
        assert!(page("https://MÜNCHEN.de").matches_any(&["https://xn--mnchen-3ya.de"]));
    }

    #[test]
    fn unicode_public_suffixes_apply_to_punycode_hosts() {
        // `公司.cn` is a public suffix; the list stores it in Unicode, URLs carry punycode.
        let a = page("https://a.xn--55qx5d.cn");
        assert_eq!(a.as_str(), "a.xn--55qx5d.cn");
        assert!(!a.matches_any(&["https://b.xn--55qx5d.cn"]));
        assert!(!page("https://www.a.公司.cn").matches_any(&["b.公司.cn"]));
        assert!(refused("https://xn--55qx5d.cn", PagePolicy::RELEASE));
    }

    #[test]
    fn hosts_with_empty_labels_have_no_site() {
        for url in [
            "https://evil..com",
            "https://a.co..uk",
            "https://alice.github..io",
            "https://x..github.io",
            "https://example.com..",
        ] {
            assert!(refused(url, PagePolicy::RELEASE), "{url}");
        }
        assert_eq!(Site::from_saved_url("bank..com"), None);
    }

    #[test]
    fn trailing_dot_and_case_are_normalized() {
        assert!(page("https://Example.COM./").matches_any(&["example.com"]));
        assert!(page("https://example.com").matches_any(&["  HTTPS://EXAMPLE.com./login  "]));
    }

    #[test]
    fn ip_addresses_match_exactly() {
        let router = page("https://192.168.1.1/admin");
        assert_eq!(router.as_str(), "192.168.1.1");
        assert!(router.matches_any(&["192.168.1.1:8443"]));
        assert!(!router.matches_any(&["192.168.1.2"]));
        // WHATWG normalizes other IPv4 spellings.
        assert!(page("https://0xC0.168.1.1").matches_any(&["192.168.1.1"]));
        assert!(page("https://[2001:db8::1]").matches_any(&["https://[2001:0db8:0:0::1]"]));
    }

    #[test]
    fn saved_urls_are_parsed_leniently_but_safely() {
        let github = page("https://github.com/login");
        assert!(github.matches_any(&["github.com"]));
        assert!(github.matches_any(&["http://github.com"]));
        assert!(github.matches_any(&["github.com:8443/path"]));
        assert!(github.matches_any(&["nonsense", "", "https://gist.github.com"]));
        for saved in [
            "ftp://github.com",
            "javascript:alert(1)",
            "not a url",
            "",
            "https://",
        ] {
            assert!(!github.matches_any(&[saved]), "{saved}");
        }
    }

    #[test]
    fn other_schemes_without_slashes_do_not_match() {
        let github = page("https://github.com");
        for saved in [
            "mailto:a@github.com",
            "javascript:443@github.com",
            "user:pw@github.com",
        ] {
            assert_eq!(Site::from_saved_url(saved), None, "{saved}");
            assert!(!github.matches_any(&[saved]), "{saved}");
        }
        assert!(github.matches_any(&["https://user@github.com"]));
    }

    #[test]
    fn saved_urls_with_a_url_in_the_query_still_match() {
        assert!(
            page("https://github.com/login")
                .matches_any(&["github.com/login?return_to=https://github.com/settings"])
        );
        let local = Site::from_page_url("http://localhost:3000", PagePolicy::DEV).unwrap();
        assert!(local.matches_any(&["localhost:3000/cb?u=http://x"]));
    }
}
