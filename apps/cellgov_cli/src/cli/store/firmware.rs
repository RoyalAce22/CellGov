//! `cellgov firmware install`.

use std::path::Path;

use cellgov_terminal::caps::RenderFlags;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::FirmwareInstallArgs;

#[cfg(feature = "decrypt")]
const EXIT_KERNEL_OMITTED: i32 = crate::cli::exit_codes::command_specific(42);

#[cfg(feature = "decrypt")]
use cellgov_install::firmware_install::{
    FirmwareInstallError, FirmwareInstallOutcome, KernelCompletionOutcome, ManifestOmission,
    PackageSummary, SelfCompletion,
};
#[cfg(feature = "decrypt")]
use cellgov_install::progress::FIRMWARE_TASK;
#[cfg(feature = "decrypt")]
use cellgov_install::store::CoreOsRecord;
#[cfg(feature = "decrypt")]
use cellgov_terminal::progress::ProgressBar;

#[cfg(feature = "decrypt")]
use super::{container_label, install_caps, map_container, megabytes, vault};

#[cfg(not(feature = "decrypt"))]
pub(crate) fn install(
    _args: &FirmwareInstallArgs,
    _store: &Path,
    _render: RenderFlags,
    _v: bool,
) -> Result<CommandExitCode, CommandError> {
    crate::cli::store::decrypt_disabled("firmware install")
}

/// Install system software from a PUP into `store`, or with
/// `--kernel-only` add the kernel and the hypervisor to the entry the
/// PUP already installed.
#[cfg(feature = "decrypt")]
pub(crate) fn install(
    args: &FirmwareInstallArgs,
    store: &Path,
    render: RenderFlags,
    verbose: bool,
) -> Result<CommandExitCode, CommandError> {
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
        install_caps(render),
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
    if verbose {
        for p in &outcome.packages {
            println!("  {}", package_summary_line(p));
        }
    }
    report_packages(&outcome);
    report_omissions(&outcome.omissions);
    report_core_os(&outcome.core_os);
    super::report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}

/// Reports what the install did with each package beside those of
/// `dev_flash/` and CoreOS, and an old tree that is still on the host.
#[cfg(feature = "decrypt")]
pub(super) fn report_packages(outcome: &FirmwareInstallOutcome) {
    for line in package_lines(
        outcome.dev_flash3_files,
        &outcome.unknown_packages,
        &outcome.not_installed,
    ) {
        print_report_line(line);
    }
    if let Some(tree) = &outcome.old_tree_left {
        eprintln!(
            "  the replaced tree {} is not fully removed: {}; the next install with --force or \
             uninstall of {} removes it",
            tree.path.display(),
            tree.reason,
            outcome.version,
        );
    }
}

/// The report lines of [`report_packages`] for the packages. The caller
/// prints an `Ok` line to stdout and an `Err` line to stderr.
///
/// Each package that the installer does not know has a line of its own,
/// because it can hold files that the installed tree does not have.
#[cfg(feature = "decrypt")]
fn package_lines(
    dev_flash3_files: Option<usize>,
    unknown: &[String],
    not_installed: &[String],
) -> Vec<Result<String, String>> {
    let mut lines = vec![match dev_flash3_files {
        Some(files) => Ok(format!("  dev_flash3: {}", plural(files, "file", "files"))),
        None => {
            Err("  dev_flash3 not installed: the PUP carries no dev_flash3_* package".to_string())
        }
    }];
    lines.extend((unknown.iter()).map(|name| {
        Err(format!(
            "  {name} not installed: the installer does not know this package"
        ))
    }));
    if !not_installed.is_empty() {
        lines.push(Ok(format!(
            "  not installed, no files for the store: {}",
            not_installed.join(", ")
        )));
    }
    lines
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
/// `block_line` is the line the recorded block gives the SELF. The
/// caller prints an `Ok` line to stdout and an `Err` line to stderr.
#[cfg(feature = "decrypt")]
fn completion_lines(
    what: &str,
    completion: &SelfCompletion,
    block_line: Result<String, String>,
) -> Vec<Result<String, String>> {
    match completion {
        SelfCompletion::Written | SelfCompletion::Absent => vec![block_line],
        SelfCompletion::Replaced => vec![
            block_line,
            Ok(format!(
                "  the {what} already stored there was written over"
            )),
        ],
        SelfCompletion::Kept { reason } => vec![Err(format!(
            "  {what} not unpacked: {reason}; the {what} already stored there is kept, and the \
             record still names it"
        ))],
    }
}

#[cfg(feature = "decrypt")]
fn print_report_line(line: Result<String, String>) {
    match line {
        Ok(line) => println!("{line}"),
        Err(line) => eprintln!("{line}"),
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

/// Lists the modules absent from `firmware.toml`, even outside verbose mode.
#[cfg(feature = "decrypt")]
pub(super) fn report_omissions(omissions: &[ManifestOmission]) {
    if omissions.is_empty() {
        return;
    }
    eprintln!(
        "  {} not covered by firmware.toml (the install is complete; \
         these carry no module image to hash):",
        plural(omissions.len(), "file", "files"),
    );
    for o in omissions {
        match o {
            ManifestOmission::Undecryptable { path, reason } => {
                eprintln!("    {path}: undecryptable: {reason}");
            }
            ManifestOmission::NotAModule { path, len } => {
                eprintln!("    {path}: neither an SCE container nor an ELF ({len} bytes)");
            }
        }
    }
}

#[cfg(feature = "decrypt")]
pub(super) fn report_core_os(core_os: &CoreOsRecord) {
    print_report_line(kernel_line(core_os));
    print_report_line(hypervisor_line(core_os));
}

#[cfg(feature = "decrypt")]
fn kernel_line(core_os: &CoreOsRecord) -> Result<String, String> {
    match (&core_os.kernel, &core_os.omission) {
        (Some(kernel), _) => Ok(format!(
            "  kernel {} (as stored, sha256 {}; {} in the CoreOS table)",
            kernel.path,
            kernel.stored_sha256.to_hex(),
            plural(core_os.files.len(), "file", "files"),
        )),
        (None, Some(why)) => Err(format!(
            "  kernel not unpacked (the dev_flash tree is unaffected): {why}"
        )),
        (None, None) => Err("  kernel not unpacked (the dev_flash tree is unaffected)".to_string()),
    }
}

/// Reports a missing hypervisor even when the install block records no omission.
#[cfg(feature = "decrypt")]
fn hypervisor_line(core_os: &CoreOsRecord) -> Result<String, String> {
    match (&core_os.lv1, &core_os.lv1_omission) {
        (Some(lv1), _) => Ok(format!(
            "  hypervisor {} (as stored, sha256 {})",
            lv1.path,
            lv1.stored_sha256.to_hex(),
        )),
        (None, Some(why)) => Err(format!("  hypervisor not unpacked: {why}")),
        (None, None) => Err("  hypervisor not unpacked".to_string()),
    }
}

#[cfg(feature = "decrypt")]
fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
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
#[path = "tests/firmware_tests.rs"]
mod tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/kernel_only_exit_tests.rs"]
mod kernel_only_exit_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/hypervisor_line_tests.rs"]
mod hypervisor_line_tests;

#[cfg(all(test, feature = "decrypt"))]
#[path = "tests/completion_lines_tests.rs"]
mod completion_lines_tests;
