use std::io::Cursor;

use sarout_core::MemoryKeyStore;
use tempfile::TempDir;

use super::*;

// Real Argon2 parameters take minutes in a debug build.
const FAST_KDF: KdfParams = KdfParams {
    mem_kib: 8,
    iterations: 1,
    parallelism: 1,
};
const MASTER: &str = "correct horse battery";

struct Harness {
    dir: TempDir,
    keys: MemoryKeyStore,
}

/// Like `Lines`, but as if a person were typing, so new secrets are confirmed.
struct Typed(Lines<Cursor<String>>);

impl SecretInput for Typed {
    fn read(&mut self, prompt: &str) -> Result<Zeroizing<String>> {
        self.0.read(prompt)
    }

    fn confirms(&self) -> bool {
        true
    }
}

impl Harness {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            keys: MemoryKeyStore::default(),
        }
    }

    fn vault_path(&self) -> PathBuf {
        self.dir.path().join("vault.db")
    }

    fn run_with(&self, args: &[&str], secrets: &mut dyn SecretInput) -> Result<String> {
        let cli = Cli::try_parse_from(std::iter::once("sarout").chain(args.iter().copied()))
            .expect("arguments parse");
        let mut out = Vec::new();
        let mut ctx = Context {
            vault_path: self.vault_path(),
            key_store: &self.keys,
            kdf: FAST_KDF,
            secrets,
            out: &mut out,
        };
        run(cli.command, &mut ctx)?;
        Ok(String::from_utf8(out).unwrap())
    }

    /// Runs with `--password-stdin` style input; every secret given must be read.
    fn run(&self, args: &[&str], secrets: &[&str]) -> Result<String> {
        let mut input = Lines(Cursor::new(
            secrets
                .iter()
                .map(|s| format!("{s}\r\n"))
                .collect::<String>(),
        ));
        let output = self.run_with(args, &mut input)?;
        let mut rest = String::new();
        input.0.read_line(&mut rest).unwrap();
        assert!(rest.is_empty(), "unread secrets: {rest:?}");
        Ok(output)
    }

    fn init(&self) -> String {
        self.run(&["init"], &[MASTER]).unwrap()
    }

    fn add_login(&self, title: &str, password: &str) -> String {
        let args = [
            "add",
            "--title",
            title,
            "--username",
            "example-user",
            "--url",
            "example.com",
        ];
        self.run(&args, &[MASTER, password])
            .unwrap()
            .trim()
            .to_owned()
    }
}

#[test]
fn full_round_trip() {
    let h = Harness::new();
    let init = h.init();
    assert!(init.contains("SR1-"), "emergency kit printed");
    assert!(h.run(&["unlock"], &[MASTER]).unwrap().contains("0 items"));

    let id = h.add_login("Example", "item-password-1");
    let list = h.run(&["list"], &[MASTER]).unwrap();
    assert!(list.contains(&id) && list.contains("Example") && list.contains("example-user"));

    let hidden = h.run(&["get", &id], &[MASTER]).unwrap();
    assert!(!hidden.contains("item-password-1"));
    let shown = h.run(&["get", &id, "--show"], &[MASTER]).unwrap();
    assert!(shown.contains("item-password-1") && shown.contains("example.com"));

    h.run(&["edit", &id, "--password"], &[MASTER, "item-password-2"])
        .unwrap();
    let shown = h.run(&["get", &id, "--show"], &[MASTER]).unwrap();
    assert!(shown.contains("item-password-2") && shown.contains("1 old passwords"));

    h.run(&["rm", &id], &[MASTER]).unwrap();
    assert_eq!(h.run(&["list"], &[MASTER]).unwrap(), "");
    assert!(matches!(
        h.run(&["get", &id], &[MASTER]),
        Err(CliError::Core(Error::ItemNotFound(_)))
    ));
}

#[test]
fn notes_can_be_added_and_edited() {
    let h = Harness::new();
    h.init();
    let id = h
        .run(
            &["add", "--note", "--title", "Wifi", "--notes", "line one"],
            &[MASTER],
        )
        .unwrap()
        .trim()
        .to_owned();
    h.run(&["edit", &id, "--notes", "line two"], &[MASTER])
        .unwrap();
    let shown = h.run(&["get", &id], &[MASTER]).unwrap();
    assert!(shown.contains("note") && shown.contains("line two"));
    assert!(matches!(
        h.run(&["edit", &id, "--username", "someone"], &[MASTER]),
        Err(CliError::Usage(_))
    ));
}

#[test]
fn wrong_master_password_is_rejected() {
    let h = Harness::new();
    h.init();
    assert!(matches!(
        h.run(&["list"], &["not the password"]),
        Err(CliError::Core(Error::WrongCredentials))
    ));
}

#[test]
fn passwd_replaces_the_master_password() {
    let h = Harness::new();
    h.init();
    let id = h.add_login("Example", "item-password");
    h.run(&["passwd"], &[MASTER, "a brand new password"])
        .unwrap();
    assert!(matches!(
        h.run(&["list"], &[MASTER]),
        Err(CliError::Core(Error::WrongCredentials))
    ));
    let shown = h
        .run(&["get", &id, "--show"], &["a brand new password"])
        .unwrap();
    assert!(shown.contains("item-password"));
}

#[test]
fn init_refuses_weak_passwords_and_existing_vaults() {
    let h = Harness::new();
    assert!(matches!(
        h.run(&["init"], &["short"]),
        Err(CliError::Core(Error::WeakPassword))
    ));
    assert!(!h.vault_path().exists());
    h.init();
    // Refused before any prompt: no secret is read.
    assert!(matches!(
        h.run(&["init"], &[]),
        Err(CliError::Core(Error::AlreadyExists))
    ));
}

#[test]
fn init_reuses_the_stored_secret_key() {
    let h = Harness::new();
    let key = SecretKey::generate().unwrap();
    h.keys.save(&key).unwrap();
    let init = h.init();
    assert!(init.contains(key.to_kit_string().as_str()));
}

#[test]
fn missing_vault_or_secret_key_fails_before_the_prompt() {
    let h = Harness::new();
    assert!(matches!(h.run(&["list"], &[]), Err(CliError::NoVault(_))));
    h.init();
    let other_device = Harness {
        dir: h.dir,
        keys: MemoryKeyStore::default(),
    };
    assert!(matches!(
        other_device.run(&["list"], &[]),
        Err(CliError::Core(Error::MissingSecretKey))
    ));
}

#[test]
fn stdin_running_out_is_an_error() {
    let h = Harness::new();
    h.init();
    assert!(matches!(
        h.run(&["add", "--title", "Example"], &[MASTER]),
        Err(CliError::MissingInput)
    ));
}

#[test]
fn a_byte_order_mark_is_not_part_of_the_password() {
    let h = Harness::new();
    // A UTF-8 file saved "with BOM" and piped into --password-stdin.
    h.run(&["init"], &[&format!("\u{FEFF}{MASTER}")]).unwrap();
    assert!(h.run(&["unlock"], &[MASTER]).is_ok());
}

#[test]
fn typed_new_secrets_must_match() {
    let h = Harness::new();
    let mut typed = Typed(Lines(Cursor::new(format!("{MASTER}\n{MASTER}x\n"))));
    assert!(matches!(
        h.run_with(&["init"], &mut typed),
        Err(CliError::Mismatch)
    ));
    let mut typed = Typed(Lines(Cursor::new(format!("{MASTER}\n{MASTER}\n"))));
    h.run_with(&["init"], &mut typed).unwrap();
}

#[test]
fn edit_without_changes_asks_for_nothing() {
    let h = Harness::new();
    h.init();
    let id = h.add_login("Example", "item-password");
    assert!(matches!(
        h.run(&["edit", &id], &[]),
        Err(CliError::Usage("nothing to change"))
    ));
}

#[test]
fn generated_login_passwords_are_stored() {
    let h = Harness::new();
    h.init();
    let id = h
        .run(&["add", "--title", "Example", "--generate"], &[MASTER])
        .unwrap()
        .trim()
        .to_owned();
    let shown = h.run(&["get", &id, "--show"], &[MASTER]).unwrap();
    let password = shown
        .lines()
        .find_map(|line| line.strip_prefix("password:  "))
        .unwrap();
    assert_eq!(password.len(), 20);
}

#[test]
fn gen_follows_its_options() {
    let h = Harness::new();
    let out = h
        .run(&["gen", "--length", "32", "--no-symbols"], &[])
        .unwrap();
    let password = out.trim();
    assert_eq!(password.len(), 32);
    assert!(password.chars().all(|c| c.is_ascii_alphanumeric()));

    let out = h
        .run(
            &["gen", "--passphrase", "--words", "4", "--separator", " "],
            &[],
        )
        .unwrap();
    assert_eq!(out.trim().split(' ').count(), 4);

    assert_eq!(
        h.run(&["gen", "--max-length", "12"], &[])
            .unwrap()
            .trim()
            .len(),
        12
    );
    assert!(matches!(
        h.run(&["gen", "--length", "2"], &[]),
        Err(CliError::Core(Error::InvalidGeneratorOptions(_)))
    ));
}

#[test]
fn conflicting_flags_are_rejected_by_the_parser() {
    for args in [
        &["sarout", "gen", "--passphrase", "--length", "20"][..],
        &["sarout", "gen", "--words", "4"],
        &["sarout", "add", "--note", "--title", "t", "--username", "u"],
        &[
            "sarout",
            "edit",
            "00000000-0000-0000-0000-000000000000",
            "--password",
            "--generate",
        ],
        &["sarout", "get", "not-a-uuid"],
    ] {
        assert!(Cli::try_parse_from(args).is_err(), "{args:?}");
    }
}

#[test]
fn control_characters_are_not_printed() {
    let h = Harness::new();
    h.init();
    let id = h.add_login("Evil\u{1b}[2J\ntitle", "item-password");
    let list = h.run(&["list"], &[MASTER]).unwrap();
    assert!(!list.contains('\u{1b}'));
    assert_eq!(list.lines().count(), 1);
    assert!(
        h.run(&["get", &id], &[MASTER])
            .unwrap()
            .contains("Evil\u{FFFD}[2J\u{FFFD}title")
    );
}

#[test]
fn bidi_and_invisible_characters_are_not_printed() {
    let h = Harness::new();
    h.init();
    h.add_login(
        "Bank\u{202E}lapyap\u{200B}\u{2066}x\u{2069}",
        "item-password",
    );
    let list = h.run(&["list"], &[MASTER]).unwrap();
    for c in ['\u{202E}', '\u{200B}', '\u{2066}', '\u{2069}'] {
        assert!(!list.contains(c), "{c:?}");
    }
    assert!(list.contains("Bank\u{FFFD}lapyap\u{FFFD}\u{FFFD}x\u{FFFD}"));
}

#[test]
fn a_shown_password_with_control_characters_says_so() {
    let h = Harness::new();
    h.init();
    let plain = h.add_login("Plain", "item-password");
    let shown = h.run(&["get", &plain, "--show"], &[MASTER]).unwrap();
    assert!(!shown.contains("control characters"));

    let odd = h.add_login("Odd", "item\u{7}password");
    let shown = h.run(&["get", &odd, "--show"], &[MASTER]).unwrap();
    assert!(!shown.contains('\u{7}'));
    assert!(shown.contains("item\u{FFFD}password") && shown.contains("control characters"));
}
