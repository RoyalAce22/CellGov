//! `cellgov title install`.

use std::path::PathBuf;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

#[cfg(feature = "decrypt")]
use cellgov_install::container::{self, Container};
#[cfg(feature = "decrypt")]
use cellgov_install::game_install::{
    self, InstallOptions, ShippedFirmware, ShippedFirmwareDisposition,
};
#[cfg(feature = "decrypt")]
use cellgov_install::progress::INSTALL_TASK;
#[cfg(feature = "decrypt")]
use cellgov_terminal::progress::ProgressBar;

#[cfg(feature = "decrypt")]
use crate::cli::store::firmware_report;
#[cfg(feature = "decrypt")]
use crate::cli::store::{
    container_label, install_caps, map_container, megabytes, report_rename_retries, vault,
};

pub(super) const EXAMPLES: Examples = Examples {
    path: "title install",
    lines: &[
        "cellgov title install dumps/NPUA80001/flow.pkg --rap dumps/NPUA80001/flow.rap",
        "cellgov title install dumps/BCES00664/wipeout.iso",
    ],
};

/// `cellgov title install`
#[derive(Debug, clap::Args)]
pub(crate) struct InstallArgs {
    /// A PKG or a decrypted ISO; the container kind is read from the
    /// file.
    #[arg(value_name = "PKG|ISO")]
    pub path: PathBuf,
    /// RAP for a license-1/2 NPDRM title.
    #[arg(long, value_name = "PATH")]
    pub rap: Option<PathBuf>,
    /// Replace an existing install of this title.
    #[arg(long)]
    pub force: bool,
    /// Leave the system software a disc image ships uninstalled and
    /// unrecorded, instead of registering it as the firmware entry the
    /// title was certified against.
    #[arg(long)]
    pub no_firmware: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for InstallArgs {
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
pub(super) fn run(args: &InstallArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    args.output.store_root(globals.vfs_root.as_deref())?;
    crate::cli::store::decrypt_disabled("title install")
}

/// Install a base title, routed by the container the file holds.
#[cfg(feature = "decrypt")]
pub(super) fn run(args: &InstallArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let store = &args.output.store_root(globals.vfs_root.as_deref())?;
    let data = map_container(&args.path)?;
    let head = &data[..data.len().min(container::SNIFF_LEN)];
    let kind = container::sniff(head).ok_or_else(|| {
        CommandError::failed(format!(
            "title install: {} is neither a PKG (magic 0x7F PKG) nor an ISO9660 image \
             (CD001 at sector 16)",
            args.path.display(),
        ))
    })?;
    // The sniff alone decides this mismatch, so it comes before the
    // vault load and the RAP read. Either of those would otherwise
    // report its own failure in place of the misuse.
    if kind == Container::Iso && args.rap.is_some() {
        return Err(CommandError::failed(
            "--rap names an NPDRM license; a disc image carries none",
        ));
    }
    if kind == Container::Pkg && args.no_firmware {
        return Err(CommandError::failed(
            "--no-firmware declines the system software a disc image ships; a PKG ships none",
        ));
    }
    // Vault before install: a missing one should not cost a full
    // container read first.
    let keys = vault(store)?;
    let rap_data = args
        .rap
        .as_ref()
        .map(|path| {
            std::fs::read(path).map_err(|error| {
                CommandError::failed(format!("failed to read RAP {}: {error}", path.display()))
            })
        })
        .transpose()?;

    println!(
        "cellgov: installing {} from {} ({:.1} MB)",
        match kind {
            Container::Pkg => "game",
            Container::Iso => "disc",
        },
        args.path.display(),
        megabytes(data.len()),
    );

    let outcome = ProgressBar::run(
        install_caps(globals.render()),
        &INSTALL_TASK,
        &container_label(&args.path),
        |reporter| {
            let options = InstallOptions {
                force: args.force,
                shipped_firmware: !args.no_firmware,
                progress: reporter,
            };
            match kind {
                Container::Pkg => {
                    game_install::install_pkg(&data, rap_data.as_deref(), &keys, store, options)
                }
                Container::Iso => game_install::install_iso(&data, &keys, store, options),
            }
        },
    );
    let outcome = match outcome {
        Ok(o) => o,
        Err(e) => {
            eprintln!("title install failed: {e}");
            return Ok(CommandExitCode::new(crate::cli::exit_codes::FAILED));
        }
    };

    match kind {
        // A disc install has no NPD header and no license: the content
        // id repeats the title id, and no RAP applies.
        Container::Iso => {
            println!(
                "  title {}: {} files -> {}",
                outcome.title_id,
                outcome.file_count,
                outcome.game_dir.display(),
            );
            println!("  record {}", outcome.record_path.display());
            report_shipped_firmware(outcome.shipped_firmware.as_ref(), args.no_firmware);
        }
        Container::Pkg => {
            println!(
                "  title {} (content {}): {} files -> {}",
                outcome.title_id,
                outcome.content_id,
                outcome.file_count,
                outcome.game_dir.display(),
            );
            println!(
                "  RAP {}, record {}",
                if outcome.rap_installed {
                    "installed"
                } else {
                    "not installed (none required)"
                },
                outcome.record_path.display(),
            );
            if outcome.rap_ignored {
                println!(
                    "  note: this title is not RAP-keyed (free license, or no NPD header); \
                     the supplied RAP was not installed"
                );
            }
        }
    }
    report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}

#[cfg(feature = "decrypt")]
fn report_shipped_firmware(shipped: Option<&ShippedFirmware>, declined: bool) {
    let Some(shipped) = shipped else {
        if declined {
            println!(
                "  firmware: not registered (--no-firmware); the title records no shipped version"
            );
        } else {
            println!("  firmware: the disc carries no PS3_UPDATE/PS3UPDAT.PUP");
        }
        return;
    };
    match &shipped.disposition {
        ShippedFirmwareDisposition::Installed(fw) => {
            println!(
                "  firmware {} (shipped with this disc): {} files -> {}",
                fw.version,
                fw.files,
                fw.entry_dir.display(),
            );
            println!(
                "  manifest {} ({} entries), record {}",
                fw.manifest_path.display(),
                fw.manifest_entries,
                fw.record_path.display(),
            );
            firmware_report::report_packages(fw);
            firmware_report::report_omissions(&fw.omissions);
            firmware_report::report_core_os(&fw.core_os);
            report_rename_retries(fw.rename_retries);
        }
        ShippedFirmwareDisposition::AlreadyInstalled { same_pup } => {
            println!(
                "  firmware {} (shipped with this disc): already installed{}",
                shipped.version,
                if *same_pup {
                    ""
                } else {
                    ", from a different PS3UPDAT.PUP of the same version"
                },
            );
        }
    }
}
