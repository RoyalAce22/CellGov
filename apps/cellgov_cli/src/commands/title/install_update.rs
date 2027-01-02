//! `cellgov title install-update`.

use std::path::PathBuf;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

#[cfg(feature = "decrypt")]
use cellgov_install::game_install::{self, InstallOptions};
#[cfg(feature = "decrypt")]
use cellgov_install::progress::INSTALL_TASK;
#[cfg(feature = "decrypt")]
use cellgov_terminal::progress::ProgressBar;

#[cfg(feature = "decrypt")]
use crate::cli::store::{
    container_label, install_caps, map_container, megabytes, report_rename_retries, vault,
};

pub(super) const EXAMPLES: Examples = Examples {
    path: "title install-update",
    lines: &["cellgov title install-update dumps/NPUA80068/sshd-1.02.pkg"],
};

/// `cellgov title install-update`
#[derive(Debug, clap::Args)]
pub(crate) struct InstallUpdateArgs {
    /// The container to install.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Replace what is already installed there.
    #[arg(long)]
    pub force: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for InstallUpdateArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: Reads::Yes,
            verbose: Reads::No,
            force_ansi: Reads::Yes,
        }
    }
}

#[cfg(not(feature = "decrypt"))]
pub(super) fn run(
    args: &InstallUpdateArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    args.output.store_root(globals.vfs_root.as_deref())?;
    crate::cli::store::decrypt_disabled("title install-update")
}

/// Install a GD/HG update PKG over an installed base.
#[cfg(feature = "decrypt")]
pub(super) fn run(
    args: &InstallUpdateArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let store = &args.output.store_root(globals.vfs_root.as_deref())?;
    let pkg_data = map_container(&args.path)?;
    let keys = vault(store)?;

    println!(
        "cellgov: installing update from {} ({:.1} MB)",
        args.path.display(),
        megabytes(pkg_data.len()),
    );

    let outcome = ProgressBar::run(
        install_caps(globals.render()),
        &INSTALL_TASK,
        &container_label(&args.path),
        |reporter| {
            game_install::install_update_pkg(
                &pkg_data,
                &keys,
                store,
                InstallOptions {
                    force: args.force,
                    progress: reporter,
                    ..Default::default()
                },
            )
        },
    );
    let outcome = match outcome {
        Ok(o) => o,
        Err(e) => {
            eprintln!("title install-update failed: {e}");
            return Ok(CommandExitCode::new(crate::cli::exit_codes::FAILED));
        }
    };

    println!(
        "  title {} (content {}) update {}: {} files -> {}",
        outcome.title_id,
        outcome.content_id,
        outcome.version,
        outcome.file_count,
        outcome.update_dir.display(),
    );
    println!("  record {}", outcome.record_path.display());
    if outcome.replaced {
        println!("  --force replaced the version that was installed there");
    }
    if outcome.orphan {
        eprintln!(
            "  no base is installed for {}; this update patches nothing until one is",
            outcome.title_id
        );
    }
    report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}
