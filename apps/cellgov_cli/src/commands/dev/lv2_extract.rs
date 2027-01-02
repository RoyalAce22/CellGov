//! Extracts one installed firmware's stored LV2 kernel.

use std::path::{Path, PathBuf};

use cellgov_install::kernel_decrypt::{decrypt_stored_kernel, DecryptedKernel, KernelDecryptError};
use cellgov_install::keys::{version_label, KeyVault, KeyVaultError};
use cellgov_install::manifest::{sha256_of, Sha256};
use cellgov_install::store::{KernelAbsence, KernelRecord};

use crate::boot_log::mask_of_process;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::keys::install_root_of;
use crate::cli::parse::{Globals, GlobalsRead, OutputFormat, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::composition::refusal::firmware_refusal;
use cellgov_install::store::inventory::{FirmwareEntry, InventoryError, StoreInventory};
use cellgov_install::store::select::{select_firmware, FirmwareSelectError};

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev lv2-extract",
    lines: &[
        "cellgov dev lv2-extract --fw 4.93 --output-dir ../cellgov-output",
        "cellgov dev lv2-extract --output-dir ../cellgov-output --format json",
    ],
};

/// `cellgov dev lv2-extract`
#[derive(Debug, clap::Args)]
#[command(after_help = "Firmware selection:
  --fw names an installed version. Without it, the only installed
  version is selected; none or several installed versions are refused.")]
pub(crate) struct Lv2ExtractArgs {
    /// Installed firmware version. Omit when the store holds exactly one.
    #[arg(long, value_name = "VERSION")]
    pub fw: Option<String>,
    /// Directory that receives the plaintext kernel ELF.
    #[arg(long, value_name = "DIR", required = true)]
    pub output_dir: PathBuf,
}

impl ReadsGlobals for Lv2ExtractArgs {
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

/// The schema version of [`Lv2ExtractDoc`].
const FORMAT_VERSION: u32 = 3;

#[derive(Debug, serde::Serialize)]
struct Lv2ExtractDoc {
    format_version: u32,
    firmware: String,
    kernel_version: String,
    source: String,
    output: String,
    elf_bytes: usize,
    elf_sha256: String,
}

#[derive(Debug, thiserror::Error)]
enum Lv2ExtractError {
    #[error("store inventory: {0}")]
    Inventory(#[from] InventoryError),
    #[error("{}", firmware_refusal(.0))]
    Select(#[from] FirmwareSelectError),
    #[error(
        "no firmware is installed under {root}; install one with `cellgov firmware install \
         <PS3UPDAT.PUP>`"
    )]
    NoneInstalled { root: String },
    #[error(
        "{} firmware versions are installed under {root} ({}); name the one to extract with \
         --fw",
        installed.len(),
        installed.join(", ")
    )]
    Ambiguous {
        root: String,
        installed: Vec<String>,
    },
    #[error("firmware {version}: kernel not unpacked: {reason}")]
    NotUnpacked { version: String, reason: String },
    #[error("key vault: {0}")]
    Vault(#[from] KeyVaultError),
    #[error("firmware {version}: {source}")]
    Decrypt {
        version: String,
        #[source]
        source: KernelDecryptError,
    },
    #[error("create output directory {}: {source}", path.display())]
    CreateOutputDir {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("write plaintext kernel {}: {source}", path.display())]
    WriteOutput {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("serialize extraction report: {0}")]
    Serialize(#[from] serde_json::Error),
}

pub(super) fn run(
    args: &Lv2ExtractArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let vfs_root = crate::cli::title::resolve_ps3_vfs_root(globals.vfs_root.as_deref())?;
    let doc = extract(args, &vfs_root)
        .map_err(|error| CommandError::failed(format!("lv2-extract: {error}")))?;
    match globals.format {
        OutputFormat::Json => {
            let store = install_root_of(&vfs_root);
            let json = to_json(doc, &store).map_err(|error| {
                CommandError::failed(Lv2ExtractError::Serialize(error).to_string())
            })?;
            println!("{json}");
        }
        OutputFormat::Human => {
            println!(
                "firmware {} kernel {} -> {}",
                doc.firmware, doc.source, doc.output
            );
            println!(
                "  header firmware {}; {} bytes; sha256 {}",
                doc.kernel_version, doc.elf_bytes, doc.elf_sha256
            );
        }
    }
    Ok(CommandExitCode::SUCCESS)
}

/// `doc` as JSON, with the directories of the host hidden. `store` encloses
/// the PS3 VFS root.
///
/// `output` becomes the name of the file. The caller gave its directory, so it
/// can still open the file.
fn to_json(mut doc: Lv2ExtractDoc, store: &Path) -> serde_json::Result<String> {
    doc.source = mask_of_process(store).host_path(&doc.source);
    doc.output = output_name(&doc.firmware);
    serde_json::to_string_pretty(&doc)
}

/// The name of the file that receives the kernel of `firmware`.
fn output_name(firmware: &str) -> String {
    format!("lv2_kernel-{firmware}.elf")
}

fn extract(args: &Lv2ExtractArgs, vfs_root: &Path) -> Result<Lv2ExtractDoc, Lv2ExtractError> {
    let store = install_root_of(vfs_root);
    let inventory = StoreInventory::read(&store)?;
    let managed =
        select_firmware(&inventory, args.fw.as_deref(), None).map_err(|source| match source {
            FirmwareSelectError::NoneInstalled { root } => Lv2ExtractError::NoneInstalled { root },
            FirmwareSelectError::Ambiguous { root, installed } => {
                Lv2ExtractError::Ambiguous { root, installed }
            }
            other => Lv2ExtractError::Select(other),
        })?;
    let kernel = kernel_record(&managed.entry)?;
    let vault = KeyVault::load_for_vfs(&store)?;
    let decrypted =
        decrypt_stored_kernel(&managed.entry.entry_dir, kernel, &vault).map_err(|source| {
            Lv2ExtractError::Decrypt {
                version: managed.entry.version.clone(),
                source,
            }
        })?;
    let source = kernel.path_in(&managed.entry.entry_dir);
    write_output(&args.output_dir, &managed.entry.version, &source, decrypted)
}

fn kernel_record(entry: &FirmwareEntry) -> Result<&KernelRecord, Lv2ExtractError> {
    entry
        .stored_kernel()
        .map_err(|absence| Lv2ExtractError::NotUnpacked {
            version: entry.version.clone(),
            reason: match absence {
                KernelAbsence::NotRecorded => "the install record predates stored kernels",
                KernelAbsence::Omitted(reason) => {
                    reason.unwrap_or("the install recorded no reason")
                }
            }
            .to_string(),
        })
}

fn write_output(
    output_dir: &Path,
    firmware: &str,
    source: &Path,
    kernel: DecryptedKernel,
) -> Result<Lv2ExtractDoc, Lv2ExtractError> {
    std::fs::create_dir_all(output_dir).map_err(|source| Lv2ExtractError::CreateOutputDir {
        path: output_dir.to_path_buf(),
        source,
    })?;
    let output = output_dir.join(output_name(firmware));
    std::fs::write(&output, &kernel.elf).map_err(|source| Lv2ExtractError::WriteOutput {
        path: output.clone(),
        source,
    })?;
    Ok(Lv2ExtractDoc {
        format_version: FORMAT_VERSION,
        firmware: firmware.to_string(),
        kernel_version: version_label(kernel.version),
        source: source.display().to_string(),
        output: output.display().to_string(),
        elf_bytes: kernel.elf.len(),
        elf_sha256: Sha256(sha256_of(&kernel.elf)).to_hex(),
    })
}

#[cfg(test)]
#[path = "tests/lv2_extract_tests.rs"]
mod tests;
