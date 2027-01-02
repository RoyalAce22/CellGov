//! `cellgov firmware verify`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::VerifyDoc;
use crate::cli::store::read::{finish_verify, store_root, view};
use crate::commands::store_args::VERIFY_EXIT_CODES;

use super::checked_entry::firmware_entry_doc;

pub(super) const EXAMPLES: Examples = Examples {
    path: "firmware verify",
    lines: &[
        "cellgov firmware verify 4.93",
        "cellgov firmware verify 4.93 --format json",
    ],
};

/// `cellgov firmware verify`
#[derive(Debug, clap::Args)]
#[command(after_help = VERIFY_EXIT_CODES)]
pub(crate) struct VerifyArgs {
    /// Version key of a `firmware/<key>/` entry.
    #[arg(id = "fw_version", value_name = "VERSION")]
    pub version: String,
}

impl ReadsGlobals for VerifyArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::Yes,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(args: &VerifyArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let root = &store_root(globals.vfs_root.as_deref())?;
    let version = &args.version;
    let view = view(root)?;
    let entry = view.firmware_entry(version)?;
    let keys = cellgov_install::keys::KeyVault::load_for_vfs(root)
        .map_err(|error| CommandError::failed(error.to_string()))?;
    let entry = firmware_entry_doc(&view, entry, &keys)?;

    let doc = VerifyDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        subject: version.to_string(),
        clean: entry.divergences.is_empty(),
        entries: vec![entry],
    };
    finish_verify(root, &doc, globals.format, &format!("firmware {version}"))
}
