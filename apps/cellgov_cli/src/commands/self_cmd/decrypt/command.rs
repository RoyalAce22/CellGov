//! The arguments and the handler of `self decrypt`.

use std::path::PathBuf;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::self_load::SCE_INPUT_USAGE_NOTE;
use crate::cli::title::resolve_ps3_vfs_root;

#[cfg(feature = "decrypt")]
use crate::cli::store::{megabytes, vault};
#[cfg(feature = "decrypt")]
use cellgov_install::store::hdd0_exdata_dir;
#[cfg(feature = "decrypt")]
use cellgov_install::{npdrm, sce, self_image};

pub(crate) const EXAMPLES: Examples = Examples {
    path: "self decrypt",
    lines: &["cellgov self decrypt vfs/dev_flash/sys/external/liblv2.sprx --output liblv2.elf"],
};

/// `cellgov self decrypt`
#[derive(Debug, clap::Args)]
#[command(after_help = SCE_INPUT_USAGE_NOTE)]
pub(crate) struct DecryptArgs {
    /// The SELF to decrypt.
    #[arg(value_name = "SELF")]
    pub self_path: PathBuf,
    /// Where to write the plaintext ELF (default: alongside the input).
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
    /// Use this RAP instead of the one under the VFS root.
    #[arg(long, value_name = "PATH")]
    pub rap: Option<PathBuf>,
}

impl ReadsGlobals for DecryptArgs {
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

#[cfg(not(feature = "decrypt"))]
pub(crate) fn run(_args: &DecryptArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    crate::cli::store::decrypt_disabled("self decrypt")
}

/// Write the plaintext ELF of one SELF.
#[cfg(feature = "decrypt")]
pub(crate) fn run(args: &DecryptArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let vfs_root = resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let store = crate::cli::keys::install_root_of(&vfs_root);
    let self_path = &args.self_path;
    let output_path = args.output.clone().unwrap_or_else(|| {
        let stem = self_path.file_stem().unwrap_or_default().to_string_lossy();
        self_path.with_file_name(format!("{stem}.elf"))
    });

    let keys = vault(&store)?;
    let data = std::fs::read(self_path).map_err(|error| {
        CommandError::failed(format!("failed to read {}: {error}", self_path.display()))
    })?;
    println!(
        "cellgov: decrypting {} ({:.1} MB)",
        self_path.display(),
        megabytes(data.len()),
    );

    // `Auto` covers both classes. Firmware and disc SELFs stay
    // APP-keyed; an NPDRM title finds its klicensee the way the boot
    // path does. The NPD header is plaintext, so the RAP is resolved
    // before the decrypt, and a refused RAP exits naming the file
    // rather than the license-3 free-key fallback succeeding.
    let exdata = hdd0_exdata_dir(&vfs_root);
    let rap = match npdrm::find_npd_header_info(&data) {
        Ok(Some(npd)) if self_image::is_sce_wrapped(&data) => {
            super::rap::resolve(args.rap.as_deref(), &exdata, &npd.content_id)
                .map_err(|e| CommandError::failed(e.to_string()))?
        }
        // A plaintext image and an APP-keyed SELF ask for no RAP, and a
        // chain that will not walk is the decrypt's own refusal.
        Ok(Some(_) | None) | Err(_) => None,
    };
    let lookup = |_: &npdrm::NpdHeaderInfo| Ok(rap);

    let decrypted =
        self_image::to_plaintext_elf(&data, &keys, self_image::KeyPolicy::Auto(&lookup));

    let elf = match decrypted {
        Ok(elf) => elf,
        Err(error) => {
            eprintln!("SELF decryption failed: {error}");
            // Without --rap, this arm can report an automatic RAP lookup failure.
            // The explicit RAP path returns its read error above.
            if let sce::SceError::NoRapForNpdrmTitle { .. } = error {
                eprintln!(
                "  searched {} for <content_id>.rap; pass --rap <path> for an uninstalled title",
                exdata.display()
            );
            }
            return Ok(CommandExitCode::new(crate::cli::exit_codes::FAILED));
        }
    };

    std::fs::write(&output_path, &elf).map_err(|error| {
        CommandError::failed(format!(
            "failed to write {}: {error}",
            output_path.display()
        ))
    })?;
    println!(
        "cellgov: wrote {} ({:.1} MB)",
        output_path.display(),
        megabytes(elf.len()),
    );
    Ok(CommandExitCode::SUCCESS)
}
