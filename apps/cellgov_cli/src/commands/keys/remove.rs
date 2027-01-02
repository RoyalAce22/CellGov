//! `cellgov keys remove`.

use cellgov_install::keys::{installed_keys_dir, remove_installed};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::StoreCliError;
use crate::commands::store_args::VfsOutput;

pub(super) const EXAMPLES: Examples = Examples {
    path: "keys remove",
    lines: &["cellgov keys remove"],
};

/// `cellgov keys remove`
#[derive(Debug, clap::Args)]
pub(crate) struct RemoveArgs {
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for RemoveArgs {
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

pub(super) fn run(args: &RemoveArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let store = args.output.store_root(globals.vfs_root.as_deref())?;
    let dir = installed_keys_dir(&store);
    match remove_installed(&store) {
        Ok(true) => println!("cellgov: removed {}", dir.display()),
        Ok(false) => println!("cellgov: nothing installed at {}", dir.display()),
        Err(error) => return Err(CommandError::failed(StoreCliError::from(error).to_string())),
    }
    Ok(CommandExitCode::SUCCESS)
}
