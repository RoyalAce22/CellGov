//! `cellgov keys import`.

use std::path::PathBuf;

use cellgov_install::keys::import_into;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::StoreCliError;
use crate::commands::store_args::VfsOutput;

pub(super) const EXAMPLES: Examples = Examples {
    path: "keys import",
    lines: &[
        "cellgov keys import dumps/keys/",
        "cellgov keys import dumps/keys/keys.toml --replace",
    ],
};

/// `cellgov keys import`
#[derive(Debug, clap::Args)]
pub(crate) struct ImportArgs {
    /// Keys file or directory to read.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Drop the vault already installed instead of merging into it.
    #[arg(long)]
    pub replace: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for ImportArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(args: &ImportArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let store = args.output.store_root(globals.vfs_root.as_deref())?;
    let outcome = import_into(&args.path, &store, args.replace)
        .map_err(|error| CommandError::failed(StoreCliError::from(error).to_string()))?;
    println!(
        "cellgov: {} {} into {}",
        if outcome.merged { "merged" } else { "wrote" },
        args.path.display(),
        outcome.file.display()
    );
    let vault = &outcome.vault;
    println!("  {}", vault.summary());
    for ignored in vault.ignored() {
        println!("  set aside {}: {}", ignored.at, ignored.reason);
    }
    let missing = vault.missing_for_decrypt();
    if missing.is_empty() {
        println!("  decrypt paths: ready");
    } else {
        println!("  missing for decrypt: {}", missing.join(", "));
    }
    Ok(CommandExitCode::SUCCESS)
}

#[cfg(test)]
#[path = "tests/import_tests.rs"]
mod tests;
