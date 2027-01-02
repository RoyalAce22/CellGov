//! What an install reports about a firmware entry that it wrote, for
//! `firmware install` and for the firmware that a disc ships.

use cellgov_install::firmware_install::{FirmwareInstallOutcome, ManifestOmission};
use cellgov_install::store::CoreOsRecord;

/// Reports what the install did with each package other than those of
/// `dev_flash/` and CoreOS, and an old tree that is still on the host.
pub(crate) fn report_packages(outcome: &FirmwareInstallOutcome) {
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

/// One line of an install report, with the stream that it goes to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ReportLine {
    Stdout(String),
    Stderr(String),
}

/// The report lines of [`report_packages`] for the packages.
fn package_lines(
    dev_flash3_files: Option<usize>,
    unknown: &[String],
    not_installed: &[String],
) -> Vec<ReportLine> {
    let mut lines = vec![match dev_flash3_files {
        Some(files) => {
            ReportLine::Stdout(format!("  dev_flash3: {}", plural(files, "file", "files")))
        }
        None => ReportLine::Stderr(
            "  dev_flash3 not installed: the PUP carries no dev_flash3_* package".to_string(),
        ),
    }];
    lines.extend((unknown.iter()).map(|name| {
        ReportLine::Stderr(format!(
            "  {name} not installed: the installer does not know this package"
        ))
    }));
    if !not_installed.is_empty() {
        lines.push(ReportLine::Stdout(format!(
            "  not installed, no files for the store: {}",
            not_installed.join(", ")
        )));
    }
    lines
}

pub(crate) fn print_report_line(line: ReportLine) {
    match line {
        ReportLine::Stdout(line) => println!("{line}"),
        ReportLine::Stderr(line) => eprintln!("{line}"),
    }
}

/// Lists the modules absent from `firmware.toml`, even outside verbose mode.
pub(crate) fn report_omissions(omissions: &[ManifestOmission]) {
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

pub(crate) fn report_core_os(core_os: &CoreOsRecord) {
    print_report_line(kernel_line(core_os));
    print_report_line(hypervisor_line(core_os));
}

pub(crate) fn kernel_line(core_os: &CoreOsRecord) -> ReportLine {
    match (&core_os.kernel, &core_os.omission) {
        (Some(kernel), _) => ReportLine::Stdout(format!(
            "  kernel {} (as stored, sha256 {}; {} in the CoreOS table)",
            kernel.path,
            kernel.stored_sha256.to_hex(),
            plural(core_os.files.len(), "file", "files"),
        )),
        (None, Some(why)) => ReportLine::Stderr(format!(
            "  kernel not unpacked (the dev_flash tree is unaffected): {why}"
        )),
        (None, None) => ReportLine::Stderr(
            "  kernel not unpacked (the dev_flash tree is unaffected)".to_string(),
        ),
    }
}

/// Reports a missing hypervisor even when the install block records no omission.
pub(crate) fn hypervisor_line(core_os: &CoreOsRecord) -> ReportLine {
    match (&core_os.lv1, &core_os.lv1_omission) {
        (Some(lv1), _) => ReportLine::Stdout(format!(
            "  hypervisor {} (as stored, sha256 {})",
            lv1.path,
            lv1.stored_sha256.to_hex(),
        )),
        (None, Some(why)) => ReportLine::Stderr(format!("  hypervisor not unpacked: {why}")),
        (None, None) => ReportLine::Stderr("  hypervisor not unpacked".to_string()),
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
#[path = "tests/firmware_report_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/firmware_report_hypervisor_tests.rs"]
mod hypervisor_tests;
