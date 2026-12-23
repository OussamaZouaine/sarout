//! The `sarout` development CLI. There is no session: every command that opens the vault asks for
//! the master password again (docs/PLAN.md, Phase 1).

use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Args, Parser, Subcommand};
use sarout_core::{
    CharacterOptions, Error, GeneratorOptions, ItemData, KdfParams, LockedVault, Login, Note,
    PassphraseOptions, SecretKey, SecretKeyStore, UnlockedVault, check_master_password,
    create_account, generate,
};
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

#[derive(Debug, Parser)]
#[command(
    name = "sarout",
    version,
    about = "Sarout password manager (development CLI)"
)]
pub struct Cli {
    /// Vault file [default: %APPDATA%\Sarout\vault.db]
    #[arg(long, global = true, value_name = "PATH")]
    pub vault: Option<PathBuf>,
    /// Read secrets from stdin instead of prompting: one per line, in the order they are asked
    /// for (the master password first)
    #[arg(long, global = true)]
    pub password_stdin: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Create a vault, and a Secret Key if this device has none yet
    Init,
    /// Check the master password and Secret Key
    Unlock,
    /// Add a login (asks for its password) or, with --note, a secure note
    Add(AddArgs),
    /// List items
    List,
    /// Show an item
    Get {
        id: Uuid,
        /// Also print the password
        #[arg(long)]
        show: bool,
    },
    /// Change an item
    Edit(EditArgs),
    /// Delete an item
    Rm { id: Uuid },
    /// Generate a password
    Gen(GenArgs),
    /// Change the master password
    Passwd,
}

#[derive(Debug, Args)]
pub struct AddArgs {
    #[arg(long)]
    pub title: String,
    #[arg(long, conflicts_with = "note")]
    pub username: Option<String>,
    /// Can be repeated
    #[arg(long, conflicts_with = "note")]
    pub url: Vec<String>,
    #[arg(long)]
    pub notes: Option<String>,
    /// Generate the password instead of asking for it
    #[arg(long, conflicts_with = "note")]
    pub generate: bool,
    /// Add a secure note instead of a login
    #[arg(long)]
    pub note: bool,
}

#[derive(Debug, Args)]
pub struct EditArgs {
    pub id: Uuid,
    #[arg(long)]
    pub title: Option<String>,
    #[arg(long)]
    pub username: Option<String>,
    /// Replaces every saved URL; can be repeated
    #[arg(long)]
    pub url: Vec<String>,
    #[arg(long)]
    pub notes: Option<String>,
    /// Ask for a new password
    #[arg(long, conflicts_with = "generate")]
    pub password: bool,
    /// Generate a new password
    #[arg(long)]
    pub generate: bool,
}

#[derive(Debug, Args)]
pub struct GenArgs {
    #[arg(long, conflicts_with = "passphrase")]
    pub length: Option<usize>,
    #[arg(long, conflicts_with = "passphrase")]
    pub no_upper: bool,
    #[arg(long, conflicts_with = "passphrase")]
    pub no_lower: bool,
    #[arg(long, conflicts_with = "passphrase")]
    pub no_digits: bool,
    #[arg(long, conflicts_with = "passphrase")]
    pub no_symbols: bool,
    /// Allow 0 O 1 l I
    #[arg(long, conflicts_with = "passphrase")]
    pub allow_lookalikes: bool,
    /// Generate words from the EFF large wordlist
    #[arg(long)]
    pub passphrase: bool,
    #[arg(long, requires = "passphrase")]
    pub words: Option<usize>,
    #[arg(long, requires = "passphrase")]
    pub separator: Option<char>,
    #[arg(long, requires = "passphrase")]
    pub capitalize: bool,
    /// The field's maxlength
    #[arg(long)]
    pub max_length: Option<usize>,
}

#[derive(Debug, thiserror::Error)]
pub enum CliError {
    #[error(transparent)]
    Core(#[from] Error),
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error("no vault at {0}: run `sarout init` first")]
    NoVault(PathBuf),
    #[error("stdin ended before every secret was read")]
    MissingInput,
    #[error("the passwords don't match")]
    Mismatch,
    #[error("{0}")]
    Usage(&'static str),
}

pub type Result<T, E = CliError> = std::result::Result<T, E>;

pub trait SecretInput {
    fn read(&mut self, prompt: &str) -> Result<Zeroizing<String>>;

    /// True when a person is typing, so a new secret is asked for twice.
    fn confirms(&self) -> bool {
        false
    }
}

/// Prompts on the console without echo.
pub struct Terminal;

impl SecretInput for Terminal {
    fn read(&mut self, prompt: &str) -> Result<Zeroizing<String>> {
        Ok(Zeroizing::new(rpassword::prompt_password(prompt)?))
    }

    fn confirms(&self) -> bool {
        true
    }
}

/// Reads one secret per line (`--password-stdin`).
pub struct Lines<R>(pub R);

impl<R: BufRead> SecretInput for Lines<R> {
    fn read(&mut self, _prompt: &str) -> Result<Zeroizing<String>> {
        // Sized up front so read_line doesn't reallocate and free unwiped partial copies. The
        // locked stdin's own buffer still holds the raw bytes until the process exits.
        let mut line = Zeroizing::new(String::with_capacity(1024));
        if self.0.read_line(&mut line)? == 0 {
            return Err(CliError::MissingInput);
        }
        let len = line.trim_end_matches(['\r', '\n']).len();
        line.truncate(len);
        // A file saved as "UTF-8 with BOM" starts with U+FEFF, which would become part of the
        // master password and never match what the user types at a prompt.
        if line.starts_with('\u{FEFF}') {
            line.drain(..'\u{FEFF}'.len_utf8());
        }
        Ok(line)
    }
}

pub struct Context<'a> {
    pub vault_path: PathBuf,
    pub key_store: &'a dyn SecretKeyStore,
    pub kdf: KdfParams,
    pub secrets: &'a mut dyn SecretInput,
    pub out: &'a mut dyn Write,
}

pub fn default_vault_path() -> Result<PathBuf> {
    sarout_core::default_vault_path().ok_or(CliError::Usage("APPDATA is not set; pass --vault"))
}

pub fn run(command: Command, ctx: &mut Context) -> Result<()> {
    match command {
        Command::Init => init(ctx),
        Command::Unlock => {
            let (vault, _) = open(ctx)?;
            let listing = vault.list_items()?;
            writeln!(
                ctx.out,
                "Unlocked {}: {} items",
                ctx.vault_path.display(),
                listing.items.len()
            )?;
            if !listing.unreadable.is_empty() {
                writeln!(
                    ctx.out,
                    "{} more can't be read (see `sarout list`)",
                    listing.unreadable.len()
                )?;
            }
            Ok(())
        }
        Command::Add(args) => add(ctx, args),
        Command::List => list(ctx),
        Command::Get { id, show } => get(ctx, id, show),
        Command::Edit(args) => edit(ctx, args),
        Command::Rm { id } => {
            let (mut vault, _) = open(ctx)?;
            vault.delete_item(id)?;
            writeln!(ctx.out, "Deleted {id}")?;
            Ok(())
        }
        Command::Gen(args) => gen_password(ctx, &args),
        Command::Passwd => passwd(ctx),
    }
}

fn init(ctx: &mut Context) -> Result<()> {
    // Checked before the prompts so nobody types a new password for nothing; create() still refuses
    // to overwrite if the file appears in between.
    if ctx.vault_path.exists() {
        return Err(Error::AlreadyExists.into());
    }
    let password = read_new(ctx.secrets, "New master password: ")?;
    let (_, secret_key) = create_account(&ctx.vault_path, &password, ctx.key_store, ctx.kdf)?;
    writeln!(ctx.out, "Created {}", ctx.vault_path.display())?;
    writeln!(ctx.out)?;
    writeln!(ctx.out, "Emergency kit. Your Secret Key is:")?;
    writeln!(ctx.out)?;
    writeln!(ctx.out, "    {}", secret_key.to_kit_string().as_str())?;
    writeln!(ctx.out)?;
    writeln!(
        ctx.out,
        "Write it down and keep it somewhere safe. Opening this vault on another device needs it \
         and your master password, and Sarout can't recover either."
    )?;
    Ok(())
}

fn add(ctx: &mut Context, args: AddArgs) -> Result<()> {
    let (mut vault, _) = open(ctx)?;
    let (vault_id, _) = vault
        .vaults()?
        .into_iter()
        .next()
        .ok_or(Error::UnsupportedFormat)?;
    let data = if args.note {
        let mut note = Note::default();
        note.title = args.title;
        note.notes = args.notes.unwrap_or_default();
        note.created_at = now_ms();
        ItemData::Note(note)
    } else {
        let mut password = if args.generate {
            generate(&GeneratorOptions::default(), None)?
        } else {
            read_new(ctx.secrets, "Item password: ")?
        };
        let mut login = Login::default();
        login.title = args.title;
        login.username = args.username.unwrap_or_default();
        login.urls = args.url;
        login.notes = args.notes.unwrap_or_default();
        login.password = std::mem::take(&mut *password);
        login.created_at = now_ms();
        ItemData::Login(login)
    };
    let id = vault.add_item(vault_id, &data)?;
    writeln!(ctx.out, "{id}")?;
    Ok(())
}

fn list(ctx: &mut Context) -> Result<()> {
    let (vault, _) = open(ctx)?;
    let listing = vault.list_items()?;
    for item in &listing.items {
        match &item.data {
            ItemData::Login(login) => writeln!(
                ctx.out,
                "{}  login  {}  {}",
                item.id,
                printable(&login.title).as_str(),
                printable(&login.username).as_str()
            )?,
            ItemData::Note(note) => writeln!(
                ctx.out,
                "{}  note   {}",
                item.id,
                printable(&note.title).as_str()
            )?,
            ItemData::Generated(generated) => writeln!(
                ctx.out,
                "{}  generated  {}",
                item.id,
                printable(&generated.title).as_str()
            )?,
        }
    }
    for item in &listing.unreadable {
        writeln!(
            ctx.out,
            "{}  unreadable (damaged, or saved by a newer version of Sarout)",
            printable(&item.id).as_str()
        )?;
    }
    Ok(())
}

fn get(ctx: &mut Context, id: Uuid, show: bool) -> Result<()> {
    let (vault, _) = open(ctx)?;
    let item = vault.get_item(id)?;
    let out = &mut *ctx.out;
    writeln!(out, "id:        {}", item.id)?;
    writeln!(out, "revision:  {}", item.revision)?;
    match &item.data {
        ItemData::Login(login) => {
            writeln!(out, "type:      login")?;
            writeln!(out, "title:     {}", printable(&login.title).as_str())?;
            writeln!(out, "username:  {}", printable(&login.username).as_str())?;
            for url in &login.urls {
                writeln!(out, "url:       {}", printable(url).as_str())?;
            }
            if show {
                let shown = printable(&login.password);
                writeln!(out, "password:  {}", shown.as_str())?;
                if shown.as_str() != login.password {
                    writeln!(out, "           (control characters are shown as \u{FFFD})")?;
                }
            } else {
                writeln!(out, "password:  ******** (--show to print it)")?;
            }
            writeln!(
                out,
                "history:   {} old passwords",
                login.password_history.len()
            )?;
            if !login.notes.is_empty() {
                writeln!(
                    out,
                    "notes:\n{}",
                    printable_multiline(&login.notes).as_str()
                )?;
            }
        }
        ItemData::Note(note) => {
            writeln!(out, "type:      note")?;
            writeln!(out, "title:     {}", printable(&note.title).as_str())?;
            writeln!(out, "notes:\n{}", printable_multiline(&note.notes).as_str())?;
        }
        ItemData::Generated(generated) => {
            writeln!(out, "type:      generated password")?;
            writeln!(out, "site:      {}", printable(&generated.title).as_str())?;
            if show {
                let shown = printable(&generated.password);
                writeln!(out, "password:  {}", shown.as_str())?;
            } else {
                writeln!(out, "password:  ******** (--show to print it)")?;
            }
        }
    }
    Ok(())
}

fn edit(ctx: &mut Context, args: EditArgs) -> Result<()> {
    let changes_login_only =
        args.username.is_some() || !args.url.is_empty() || args.password || args.generate;
    if args.title.is_none() && args.notes.is_none() && !changes_login_only {
        return Err(CliError::Usage("nothing to change"));
    }
    let (mut vault, _) = open(ctx)?;
    let mut item = vault.get_item(args.id)?;
    match &mut item.data {
        ItemData::Login(login) => {
            if let Some(title) = args.title {
                replace(&mut login.title, title);
            }
            if let Some(username) = args.username {
                replace(&mut login.username, username);
            }
            if !args.url.is_empty() {
                replace(&mut login.urls, args.url);
            }
            if let Some(notes) = args.notes {
                replace(&mut login.notes, notes);
            }
            if args.generate {
                let mut password = generate(&GeneratorOptions::default(), None)?;
                replace(&mut login.password, std::mem::take(&mut *password));
            } else if args.password {
                let mut password = read_new(ctx.secrets, "New item password: ")?;
                replace(&mut login.password, std::mem::take(&mut *password));
            }
        }
        ItemData::Note(note) => {
            if changes_login_only {
                return Err(CliError::Usage("a note has no username, URLs or password"));
            }
            if let Some(title) = args.title {
                replace(&mut note.title, title);
            }
            if let Some(notes) = args.notes {
                replace(&mut note.notes, notes);
            }
        }
        ItemData::Generated(_) => {
            return Err(CliError::Usage("a generated password can't be edited"));
        }
    }
    vault.update_item(args.id, &item.data)?;
    writeln!(ctx.out, "Updated {}", args.id)?;
    Ok(())
}

fn gen_password(ctx: &mut Context, args: &GenArgs) -> Result<()> {
    let options = if args.passphrase {
        let defaults = PassphraseOptions::default();
        GeneratorOptions::Passphrase(PassphraseOptions {
            words: args.words.unwrap_or(defaults.words),
            separator: args.separator.unwrap_or(defaults.separator),
            capitalize: args.capitalize,
        })
    } else {
        GeneratorOptions::Characters(CharacterOptions {
            length: args.length.unwrap_or(CharacterOptions::default().length),
            upper: !args.no_upper,
            lower: !args.no_lower,
            digits: !args.no_digits,
            symbols: !args.no_symbols,
            exclude_lookalikes: !args.allow_lookalikes,
        })
    };
    let password = generate(&options, args.max_length)?;
    writeln!(ctx.out, "{}", password.as_str())?;
    Ok(())
}

fn passwd(ctx: &mut Context) -> Result<()> {
    let (mut vault, secret_key) = open(ctx)?;
    let password = read_new(ctx.secrets, "New master password: ")?;
    check_master_password(&password)?;
    vault.change_password(&password, &secret_key, ctx.kdf)?;
    writeln!(ctx.out, "Master password changed")?;
    Ok(())
}

fn open(ctx: &mut Context) -> Result<(UnlockedVault, SecretKey)> {
    if !ctx.vault_path.exists() {
        return Err(CliError::NoVault(ctx.vault_path.clone()));
    }
    let locked = LockedVault::open(&ctx.vault_path)?;
    // Loaded before the prompt, so a missing key fails before anyone types a password.
    let secret_key = ctx.key_store.load()?.ok_or(Error::MissingSecretKey)?;
    let password = ctx.secrets.read("Master password: ")?;
    let vault = locked.unlock(&password, &secret_key, &ctx.kdf)?;
    Ok((vault, secret_key))
}

fn read_new(secrets: &mut dyn SecretInput, prompt: &str) -> Result<Zeroizing<String>> {
    let first = secrets.read(prompt)?;
    if secrets.confirms() {
        let again = secrets.read("Repeat to confirm: ")?;
        if *first != *again {
            return Err(CliError::Mismatch);
        }
    }
    Ok(first)
}

// Item fields are plain Strings: `ZeroizeOnDrop` on the item only wipes what they hold when the item
// is dropped, so a value assigned over would be freed unwiped.
fn replace<T: Zeroize>(field: &mut T, value: T) {
    field.zeroize();
    *field = value;
}

// Item fields can come from imports; control characters would let them drive the terminal
// (escape sequences) or forge extra output lines.
// The copy is wiped on drop. Its capacity covers the worst case (every char becoming the 3-byte
// U+FFFD), so it never reallocates and leaves an unwiped partial copy behind.
fn printable(text: &str) -> Zeroizing<String> {
    let mut clean = Zeroizing::new(String::with_capacity(text.len() * 3));
    clean.extend(
        text.chars()
            .map(|c| if is_unsafe_to_print(c) { '\u{FFFD}' } else { c }),
    );
    clean
}

// Bidi overrides and isolates reorder the rest of the line and zero-width characters hide, so an
// imported title could make a `list` line read like another item.
fn is_unsafe_to_print(c: char) -> bool {
    c.is_control()
        || matches!(
            c,
            '\u{061C}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{2064}'
                | '\u{2066}'..='\u{2069}'
                | '\u{FEFF}'
        )
}

fn printable_multiline(text: &str) -> Zeroizing<String> {
    let mut clean = Zeroizing::new(String::with_capacity(text.len() * 3));
    for (index, line) in text.lines().enumerate() {
        if index > 0 {
            clean.push('\n');
        }
        clean.push_str(&printable(line));
    }
    clean
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests;
