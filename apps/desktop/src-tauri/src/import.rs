//! Passwords exported as CSV by a browser. The file is read here, so its passwords never reach the
//! page.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sarout_core::{ItemData, Login, UnlockedVault};
use serde::Serialize;

use crate::session::now_ms;

// Far above any real export (about 100 bytes a row), far below what could exhaust memory.
const MAX_BYTES: u64 = 10 * 1024 * 1024;

const NOT_AN_EXPORT: &str =
    "This isn’t a password export. It needs url, username and password columns.";

// Everything Chrome, Edge, Brave and Firefox write. Another manager's file may hold notes or
// one-time codes in other columns, which an import would drop just before offering to delete it.
const COLUMNS: [&str; 11] = [
    "name",
    "url",
    "username",
    "password",
    "note",
    "httpRealm",
    "formActionOrigin",
    "guid",
    "timeCreated",
    "timeLastChanged",
    "timePasswordChanged",
];

/// A file that was read and waits for the user to confirm. The session drops it on lock.
pub struct Staged {
    pub path: PathBuf,
    pub logins: Vec<Login>,
    pub no_password: usize,
}

#[derive(Serialize)]
pub struct Preview {
    pub file: String,
    pub new: usize,
    pub already_saved: usize,
    pub no_password: usize,
}

pub fn read(path: &Path) -> Result<Staged, String> {
    let cant_read = |e: std::io::Error| format!("the file couldn’t be read: {e}");
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    fs::File::open(path)
        .map_err(cant_read)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(cant_read)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("This file is too big to be a password export.".into());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| {
        "The file isn’t UTF-8 text. Export it again and don’t open it in Excel.".to_owned()
    })?;
    let (logins, no_password) = parse(text)?;
    Ok(Staged {
        path: path.to_owned(),
        logins,
        no_password,
    })
}

// Chrome, Edge and Brave write name,url,username,password,note. Firefox writes url,username,password
// and its own columns. Errors name a line, never what is on it.
fn parse(text: &str) -> Result<(Vec<Login>, usize), String> {
    let mut reader =
        csv::Reader::from_reader(text.strip_prefix('\u{feff}').unwrap_or(text).as_bytes());
    let headers = reader.headers().map_err(|_| NOT_AN_EXPORT)?.clone();
    let column = |name: &str| {
        headers
            .iter()
            .position(|h| h.trim().eq_ignore_ascii_case(name))
    };
    let (Some(url), Some(username), Some(password)) =
        (column("url"), column("username"), column("password"))
    else {
        return Err(NOT_AN_EXPORT.into());
    };
    let name = column("name");
    let note = column("note");
    let created = column("timeCreated");
    let unknown: Vec<usize> = headers
        .iter()
        .enumerate()
        .filter(|(_, h)| !COLUMNS.iter().any(|c| h.trim().eq_ignore_ascii_case(c)))
        .map(|(at, _)| at)
        .collect();

    let now = now_ms();
    let mut logins = Vec::new();
    let mut no_password = 0;
    for (at, record) in reader.records().enumerate() {
        // Line 1 is the header; a note over several lines shifts the later numbers.
        let record = record.map_err(|_| format!("Row {} of the file is damaged.", at + 2))?;
        let cell = |column: Option<usize>| column.and_then(|c| record.get(c)).unwrap_or("");
        if unknown.iter().any(|&c| !cell(Some(c)).is_empty()) {
            return Err(
                "This file has data Sarout would lose. Import works with exports from Chrome, Edge, \
                 Brave and Firefox."
                    .into(),
            );
        }
        let address = cell(Some(url)).trim();
        // Firefox exports its own sync account, with tokens in the password column.
        if address == "chrome://FirefoxAccounts" {
            continue;
        }
        if cell(Some(password)).is_empty() {
            no_password += 1;
            continue;
        }
        let mut login = Login::default();
        login.title = match cell(name).trim() {
            "" => host(address),
            title => title.to_owned(),
        };
        if !address.is_empty() {
            login.urls.push(address.to_owned());
        }
        login.username = cell(Some(username)).to_owned();
        login.password = cell(Some(password)).to_owned();
        login.notes = cell(note).to_owned();
        // A date from the future or before 1970 is damage, and the page can't format a huge one.
        login.created_at = cell(created)
            .parse()
            .ok()
            .filter(|t| (0..=now).contains(t))
            .unwrap_or(now);
        logins.push(login);
    }
    Ok((logins, no_password))
}

// Chrome exports the sign-in page's address and Firefox only the origin, so sites compare by host.
fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    host.to_lowercase()
}

type Key = (String, String, String);

fn keys(login: &Login) -> Vec<Key> {
    let sites = if login.urls.is_empty() {
        vec![login.title.clone()]
    } else {
        login.urls.iter().map(|url| host(url)).collect()
    };
    sites
        .into_iter()
        .map(|site| (site, login.username.clone(), login.password.clone()))
        .collect()
}

/// The logins the vault doesn't have yet, without repeats. The same site and username with another
/// password counts as new: nothing saved is ever overwritten.
fn fresh(vault: &UnlockedVault, logins: &[Login]) -> Result<Vec<ItemData>, String> {
    // The notes seen for each account.
    let mut saved: HashMap<Key, HashSet<String>> = HashMap::new();
    let remember = |saved: &mut HashMap<Key, HashSet<String>>, login: &Login| {
        for key in keys(login) {
            saved
                .entry(key)
                .or_default()
                .insert(login.notes.trim().to_owned());
        }
    };
    for item in vault.list_items().map_err(|e| e.to_string())?.items {
        if let ItemData::Login(login) = &item.data {
            remember(&mut saved, login);
        }
    }
    Ok(logins
        .iter()
        .filter(|login| {
            // A note nothing saved holds would be lost, so such a row is not a repeat.
            let note = login.notes.trim();
            let new = !keys(login).iter().any(|key| {
                saved
                    .get(key)
                    .is_some_and(|notes| note.is_empty() || notes.contains(note))
            });
            remember(&mut saved, login);
            new
        })
        .map(|login| ItemData::Login(login.clone()))
        .collect())
}

pub fn preview(vault: &UnlockedVault, staged: &Staged) -> Result<Preview, String> {
    let new = fresh(vault, &staged.logins)?.len();
    Ok(Preview {
        file: staged
            .path
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
        new,
        already_saved: staged.logins.len() - new,
        no_password: staged.no_password,
    })
}

/// Adds what is new to the first vault and returns how many that was.
pub fn commit(vault: &mut UnlockedVault, logins: &[Login]) -> Result<usize, String> {
    let items = fresh(vault, logins)?;
    let (vault_id, _) = vault
        .vaults()
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or("this file holds no vault")?;
    vault
        .add_items(vault_id, &items)
        .map_err(|e| e.to_string())?;
    Ok(items.len())
}

#[cfg(test)]
mod tests {
    use sarout_core::{KdfParams, MemoryKeyStore};

    use super::*;
    use crate::session;

    const CHROME: &str = "\u{feff}name,url,username,password,note\r\n\
        GitHub,https://github.com/login,octo,\"pa,ss\"\"word\",\"line one\nline two\"\r\n\
        ,https://www.example.com/,me,secret,\r\n\
        Empty,https://empty.test/,me,,\r\n";

    const FIREFOX: &str = "\"url\",\"username\",\"password\",\"httpRealm\",\"formActionOrigin\",\"guid\",\"timeCreated\",\"timeLastChanged\",\"timePasswordChanged\"\n\
        \"https://github.com\",\"octo\",\"pa,ss\"\"word\",,\"https://github.com\",\"{1}\",\"1700000000000\",\"1\",\"1\"\n\
        \"chrome://FirefoxAccounts\",\"a@b.c\",\"{token}\",,,\"{2}\",\"1\",\"1\",\"1\"\n";

    #[test]
    fn reads_a_chrome_export() {
        let (logins, no_password) = parse(CHROME).unwrap();
        assert_eq!((logins.len(), no_password), (2, 1));
        assert_eq!(logins[0].title, "GitHub");
        assert_eq!(logins[0].password, "pa,ss\"word");
        assert_eq!(logins[0].notes, "line one\nline two");
        assert_eq!(logins[1].title, "www.example.com");
    }

    #[test]
    fn reads_a_firefox_export_without_its_sync_account() {
        let (logins, no_password) = parse(FIREFOX).unwrap();
        assert_eq!((logins.len(), no_password), (1, 0));
        assert_eq!(logins[0].title, "github.com");
        assert_eq!(logins[0].created_at, 1_700_000_000_000);
    }

    #[test]
    fn refuses_other_files_without_echoing_them() {
        for text in [
            "",
            "a,b\n1,2\n",
            "url,username,password\nx,y,hunter2,extra\n",
        ] {
            let error = parse(text).unwrap_err();
            assert!(!error.contains("hunter2"), "{error}");
        }
    }

    fn new_vault(dir: &Path) -> UnlockedVault {
        let kdf = KdfParams {
            mem_kib: 8,
            iterations: 1,
            parallelism: 1,
        };
        let keys = MemoryKeyStore::default();
        session::create(&dir.join("vault.db"), "correct horse battery", &keys, kdf)
            .unwrap()
            .0
    }

    #[test]
    fn a_lock_drops_the_file_waiting_to_be_confirmed() {
        let dir = tempfile::tempdir().unwrap();
        let session = session::Session::default();
        let staged = || Staged {
            path: PathBuf::new(),
            logins: parse(CHROME).unwrap().0,
            no_password: 0,
        };
        assert!(session.begin_import().is_err());

        let opening = session.begin_open();
        opening.finish(new_vault(dir.path())).unwrap();
        let token = session.begin_import().unwrap();
        session.stage(token, staged()).unwrap();
        session.lock();
        assert!(session.take_staged().is_none());

        // A file picked in a dialog that stayed open across that lock.
        let opening = session.begin_open();
        opening
            .finish(new_vault(&dir.path().join("again")))
            .unwrap();
        assert!(session.stage(token, staged()).is_err());
    }

    #[test]
    fn refuses_a_file_with_data_it_would_drop() {
        let text = "url,username,password,totp\nhttps://a.test,me,pw,JBSWY3DP\n";
        assert!(parse(text).is_err());
        let empty = "url,username,password,totp\nhttps://a.test,me,pw,\n";
        assert_eq!(parse(empty).unwrap().0.len(), 1);
    }

    #[test]
    fn a_row_with_a_new_note_is_not_a_repeat() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = new_vault(dir.path());
        let rows = |text| parse(text).unwrap().0;
        let bare = "url,username,password,note\nhttps://a.test,me,pw,\n";
        let noted = "url,username,password,note\nhttps://a.test,me,pw,recovery codes\n";

        assert_eq!(commit(&mut vault, &rows(bare)).unwrap(), 1);
        assert_eq!(commit(&mut vault, &rows(noted)).unwrap(), 1);
        assert_eq!(commit(&mut vault, &rows(noted)).unwrap(), 0);
        assert_eq!(commit(&mut vault, &rows(bare)).unwrap(), 0);
    }

    #[test]
    fn imports_only_what_the_vault_lacks() {
        let dir = tempfile::tempdir().unwrap();
        let mut vault = new_vault(dir.path());

        let (chrome, _) = parse(CHROME).unwrap();
        assert_eq!(commit(&mut vault, &chrome).unwrap(), 2);
        assert_eq!(commit(&mut vault, &chrome).unwrap(), 0);
        // The same login as Firefox writes it.
        let (firefox, _) = parse(FIREFOX).unwrap();
        assert_eq!(commit(&mut vault, &firefox).unwrap(), 0);

        // A changed password is a second login; a repeat within the file is one.
        let changed =
            "url,username,password\nhttps://github.com,octo,new\nhttps://github.com,octo,new\n";
        let (changed, _) = parse(changed).unwrap();
        assert_eq!(commit(&mut vault, &changed).unwrap(), 1);
        assert_eq!(vault.list_items().unwrap().items.len(), 3);
    }
}
