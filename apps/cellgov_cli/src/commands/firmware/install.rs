//! `cellgov firmware install`.

use std::path::PathBuf;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

#[cfg(feature = "decrypt")]
use cellgov_install::firmware_install::{
    FirmwareInstallError, KernelCompletionOutcome, PackageSummary, SelfCompletion,
};
#[cfg(feature = "decrypt")]
use cellgov_install::progress::FIRMWARE_TASK;
#[cfg(feature = "decrypt")]
use cellgov_terminal::progress::ProgressBar;

#[cfg(feature = "decrypt")]
use crate::cli::store::firmware_report::{
    hypervisor_line, kernel_line, print_report_line, report_core_os, report_omissions,
    report_packages, ReportLine,
};
#[cfg(feature = "decrypt")]
use crate::cli::store::{
    container_label, install_caps, map_container, megabytes, report_rename_retries, vault,
};

#[cfg(feature = "decrypt")]
const EXIT_CODES: &str = "Exit codes particular to this command:
  42  --kernel-only completed, but the PUP yielded no stored kernel";

#[cfg(feature = "decrypt")]
const EXIT_KERNEL_OMITTED: i32 = crate::cli::exit_codes::command_specific(42);

pub(super) const EXAMPLES: Examples = Examples {
    path: "firmware install",
    lines: &[
        "cellgov firmware install dumps/firmware/PS3UPDAT.PUP",
        "cellgov firmware install dumps/firmware/PS3UPDAT.PUP --force --verbose",
        "cellgov firmware install dumps/firmware/PS3UPDAT.PUP --kernel-only",
    ],
};

/// `cellgov firmware install`
#[derive(Debug, clap::Args)]
#[cfg_attr(feature = "decrypt", command(after_help = EXIT_CODES))]
pub(crate) struct InstallArgs {
    /// The PS3UPDAT.PUP to install.
    #[arg(value_name = "PATH")]
    pub path: PathBuf,
    /// Replace the version that is already installed.
    #[arg(long, conflicts_with = "kernel_only")]
    pub force: bool,
    /// Add only the LV2 kernel and lv1.self to the entry this PUP
    /// already installed; its dev_flash tree stays as it is.
    #[arg(long)]
    pub kernel_only: bool,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for InstallArgs {
    fn globals_read(&self) -> GlobalsRead {
        let bar_and_summary = Reads::unless(self.kernel_only, &["--kernel-only"]);
        GlobalsRead {
            vfs_root: Reads::Yes,
            format: Reads::No,
            quiet: bar_and_summary,
            verbose: bar_and_summary,
            force_ansi: bar_and_summary,
        }
    }
}

#[cfg(not(feature = "decrypt"))]
pub(super) fn run(args: &InstallArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    args.output.store_root(globals.vfs_root.as_deref())?;
    crate::cli::store::decrypt_disabled("firmware install")
}

/// Install system software from a PUP into the store, or with
/// `--kernel-only` add the kernel and the hypervisor to the entry the
/// PUP already installed.
#[cfg(feature = "decrypt")]
pub(super) fn run(args: &InstallArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let store = &args.output.store_root(globals.vfs_root.as_deref())?;
    // Vault before container: a missing one should not cost a full PUP
    // read first.
    let keys = vault(store)?;
    let pup_data = map_container(&args.path)?;

    if args.kernel_only {
        println!(
            "cellgov: unpacking the kernel and the hypervisor from {} ({:.1} MB) into its \
             installed entry",
            args.path.display(),
            megabytes(pup_data.len()),
        );
        let outcome = match cellgov_install::firmware_install::complete_kernel(
            &pup_data,
            &keys,
            store,
            &(),
        ) {
            Ok(outcome) => outcome,
            Err(error) => {
                return Err(CommandError::failed(format!(
                    "install --kernel-only failed: {error}"
                )))
            }
        };
        println!(
            "  firmware {}: entry {}",
            outcome.version,
            outcome.entry_dir.display()
        );
        println!("  record {}", outcome.record_path.display());
        report_completion(&outcome);
        let status = kernel_only_exit_status(&outcome.kernel);
        return Ok(CommandExitCode::new(status));
    }

    println!(
        "cellgov: installing firmware from {} ({:.1} MB)",
        args.path.display(),
        megabytes(pup_data.len()),
    );

    let outcome = ProgressBar::run(
        install_caps(globals.render()),
        &FIRMWARE_TASK,
        &container_label(&args.path),
        |reporter| {
            cellgov_install::firmware_install::install_pup(
                &pup_data, &keys, store, args.force, reporter,
            )
        },
    )
    .map_err(|e| CommandError::failed(install_failure_message(&e)))?;

    println!(
        "  firmware {}: {} files -> {}",
        outcome.version,
        outcome.files,
        outcome.entry_dir.display(),
    );
    println!(
        "  manifest {} ({} entries)",
        outcome.manifest_path.display(),
        outcome.manifest_entries,
    );
    println!("  record {}", outcome.record_path.display());
    if outcome.replaced {
        println!("  --force replaced the version that was installed there");
    }
    if globals.verbose {
        for p in &outcome.packages {
            println!("  {}", package_summary_line(p));
        }
    }
    report_packages(&outcome);
    report_omissions(&outcome.omissions);
    report_core_os(&outcome.core_os);
    report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}

/// Returns `EXIT_KERNEL_OMITTED` when this pass omits the kernel, even if an
/// earlier pass stored one.
#[cfg(feature = "decrypt")]
fn kernel_only_exit_status(kernel: &SelfCompletion) -> i32 {
    if kernel.written() {
        0
    } else {
        EXIT_KERNEL_OMITTED
    }
}

#[cfg(feature = "decrypt")]
fn report_completion(outcome: &KernelCompletionOutcome) {
    let kernel = completion_lines("kernel", &outcome.kernel, kernel_line(&outcome.core_os));
    let lv1 = completion_lines(
        "hypervisor",
        &outcome.lv1,
        hypervisor_line(&outcome.core_os),
    );
    for line in kernel.into_iter().chain(lv1) {
        print_report_line(line);
    }
}

/// The report lines for one SELF that a `--kernel-only` pass handled.
///
/// `block_line` is the line the recorded block gives the SELF.
#[cfg(feature = "decrypt")]
fn completion_lines(
    what: &str,
    completion: &SelfCompletion,
    block_line: ReportLine,
) -> Vec<ReportLine> {
    match completion {
        SelfCompletion::Written | SelfCompletion::Absent => vec![block_line],
        SelfCompletion::Replaced => vec![
            block_line,
            ReportLine::Stdout(format!(
                "  the {what} already stored there was written over"
            )),
        ],
        SelfCompletion::Kept { reason } => vec![ReportLine::Stderr(format!(
            "  {what} not unpacked: {reason}; the {what} already stored there is kept, and the \
             record still names it"
        ))],
    }
}

#[cfg(feature = "decrypt")]
fn package_summary_line(p: &PackageSummary) -> String {
    let mut line = format!("{}: {} files", p.package, p.written);
    if p.pruned > 0 {
        line.push_str(&format!(", {} pruned", p.pruned));
    }
    if p.skipped > 0 {
        line.push_str(&format!(", {} entries addressing no file", p.skipped));
    }
    line
}

#[cfg(feature = "decrypt")]
fn install_failure_message(e: &FirmwareInstallError) -> String {
    let mut message = format!("install failed: {e}");
    for line in install_failure_detail(e) {
        message.push_str(&format!("\n  {line}"));
    }
    message
}

/// The per-package and per-entry failures behind `e`, one line each.
///
/// `StagingResidue` renders only the summary counts of the fault it
/// wraps, so this function reads the detail from that wrapped cause.
#[cfg(feature = "decrypt")]
fn install_failure_detail(e: &FirmwareInstallError) -> Vec<String> {
    match e {
        FirmwareInstallError::PartialInstall {
            packages_failed,
            extract_errors,
            ..
        } => packages_failed
            .iter()
            .map(ToString::to_string)
            .chain(extract_errors.iter().map(ToString::to_string))
            .collect(),
        FirmwareInstallError::StagingResidue { cause, .. } => install_failure_detail(cause),
        _ => Vec::new(),
    }
}

#[cfg(test)]
#[path = "tests/install_tests.rs"]
mod tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/kernel_only_exit_tests.rs"]
mod kernel_only_exit_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/completion_lines_tests.rs"]
mod completion_lines_tests;
