use std::process::ExitCode;

use clap::Parser;
use sarout_cli::Cli;

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run(cli: Cli) -> sarout_cli::Result<()> {
    use std::io;

    use sarout_cli::{Context, Lines, SecretInput, Terminal};
    use sarout_core::{DpapiKeyStore, KdfParams};

    let key_store = DpapiKeyStore::default_location()?;
    let vault_path = match cli.vault {
        Some(path) => path,
        None => sarout_cli::default_vault_path()?,
    };
    let mut secrets: Box<dyn SecretInput> = if cli.password_stdin {
        Box::new(Lines(io::stdin().lock()))
    } else {
        Box::new(Terminal)
    };
    let mut stdout = io::stdout().lock();
    let mut ctx = Context {
        vault_path,
        key_store: &key_store,
        kdf: KdfParams::DEFAULT,
        secrets: secrets.as_mut(),
        out: &mut stdout,
    };
    sarout_cli::run(cli.command, &mut ctx)
}

// The Secret Key store is DPAPI, so the CLI is Windows-only for now.
#[cfg(not(windows))]
fn run(_cli: Cli) -> sarout_cli::Result<()> {
    Err(sarout_cli::CliError::Usage(
        "sarout only runs on Windows for now",
    ))
}
