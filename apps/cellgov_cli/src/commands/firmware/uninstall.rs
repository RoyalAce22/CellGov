//! `cellgov firmware uninstall`.
//! The command prints the removal plan before it asks for confirmation.

use std::path::Path;

use cellgov_boot::manifest::{ManifestError, TitleRegistry};
use cellgov_install::firmware_uninstall;

use crate::cli::confirm::confirm;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::store_root;
use crate::cli::store::{registry_dir, report_rename_retries};
use crate::commands::store_args::DRY_RUN;

pub(super) const EXAMPLES: Examples = Examples {
    path: "firmware uninstall",
    lines: &[
        "cellgov firmware uninstall 4.93 --dry-run",
        "cellgov firmware uninstall 4.93 --verify",
    ],
};

/// `cellgov firmware uninstall`
#[derive(Debug, clap::Args)]
pub(crate) struct UninstallArgs {
    /// Version key of a `firmware/<key>/` entry.
    #[arg(id = "fw_version", value_name = "VERSION")]
    pub version: String,
    /// Re-hash the installed tree against its manifest and record
    /// first.
    #[arg(long)]
    pub verify: bool,
    /// Remove it even though a committed anchor names it, or though
    /// `--verify` found the tree diverged.
    #[arg(long)]
    pub force: bool,
    /// Print the removal plan and stop.
    #[arg(long)]
    pub dry_run: bool,
}

impl ReadsGlobals for UninstallArgs {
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

pub(super) fn run(
    args: &UninstallArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let store = &store_root(globals.vfs_root.as_deref())?;
    let plan = firmware_uninstall::plan(&args.version, store)
        .map_err(|error| CommandError::failed(format!("firmware uninstall failed: {error}")))?;

    println!("cellgov: uninstall firmware {} would remove", plan.version);
    println!("  entry  {}", plan.entry_dir.display());
    println!("  record {}", plan.record_path.display());

    let anchored = match cells_anchored_on(&args.version) {
        Ok(cells) => cells,
        Err(e) => {
            eprintln!(
                "cellgov: the anchor gate did not run -- {e}; no committed anchor was checked \
                 against firmware {}",
                plan.version
            );
            Vec::new()
        }
    };
    if !anchored.is_empty() {
        println!(
            "  {} committed anchor(s) name this firmware: {}",
            anchored.len(),
            anchored.join(", ")
        );
    }

    // A dry run lists the anchors and skips the refusal that blocks removal.
    if args.dry_run {
        println!("  --dry-run: nothing was removed");
        return Ok(CommandExitCode::SUCCESS);
    }
    if !anchored.is_empty() {
        if !args.force {
            return Err(CommandError::status(
                crate::cli::exit_codes::USAGE,
                format!(
                "firmware {} is named by {} committed anchor(s) ({}); removing it turns the next \
                 `boot bench` of those cells into a resolve failure rather than a clear refusal. \
                 Pass --force to remove it anyway.",
                plan.version,
                anchored.len(),
                anchored.join(", "),
            ),
            ));
        }
        eprintln!(
            "  --force: {} committed anchor(s) name this firmware ({})",
            anchored.len(),
            anchored.join(", ")
        );
    }
    if args.verify {
        verify_before_removal(&plan, store, args.force)?;
    }
    if !confirm(
        &format!(
            "remove firmware {} (installed from PUP {})?",
            plan.version, plan.pup_sha256
        ),
        globals.answers(),
        DRY_RUN,
    ) {
        println!("cellgov: nothing was removed");
        return Ok(CommandExitCode::SUCCESS);
    }

    let outcome = firmware_uninstall::execute(&plan)
        .map_err(|error| CommandError::failed(format!("firmware uninstall failed: {error}")))?;
    println!("cellgov: uninstalled firmware {}", outcome.version);
    println!("  removed entry {}", outcome.entry_removed.display());
    println!("  removed record {}", outcome.record_removed.display());
    report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}

/// Checks the installed tree against its manifest before removal.
///
/// # Errors
///
/// Returns an error in these cases:
///
/// - Verification cannot run.
/// - The tree diverges and `force` is false.
fn verify_before_removal(
    plan: &firmware_uninstall::FirmwareUninstallPlan,
    store: &Path,
    force: bool,
) -> Result<(), CommandError> {
    let keys = cellgov_install::keys::KeyVault::load_for_vfs(store)
        .map_err(|error| CommandError::failed(format!("firmware uninstall --verify: {error}")))?;
    // If the entry has no stored kernel, verification covers its modules alone.
    let report = cellgov_install::firmware_verify::verify_firmware_entry(
        &plan.entry_dir,
        plan.core_os.as_ref(),
        &keys,
    )
    .map_err(|error| CommandError::failed(format!("firmware uninstall --verify: {error}")))?
    .report;
    for fault in &report.divergences {
        eprintln!("  {fault}");
    }
    if report.is_clean() {
        println!(
            "  verified {} artefact(s) against firmware.toml and the record before removal",
            report.matched
        );
        return Ok(());
    }
    if !force {
        return Err(CommandError::failed(format!(
            "firmware {} diverged from its record in {} of {} artefact(s); pass --force to \
             remove it anyway",
            plan.version,
            report.divergences.len(),
            report.checked(),
        )));
    }
    eprintln!(
        "  --force overrode {} artefact(s) that diverged from the record",
        report.divergences.len()
    );
    Ok(())
}

/// Every committed anchor whose cell names firmware `version`, as
/// `<title> fw <V> x <game_ver>` labels.
///
/// # Errors
///
/// Returns [`ManifestError`] when the registry does not load, or when the
/// registry or the fixture directory is absent. An empty list is a different
/// answer: no committed anchor names the version.
fn cells_anchored_on(version: &str) -> Result<Vec<String>, ManifestError> {
    cells_anchored_under(&crate::paths::workspace_root(), &registry_dir(), version)
}

fn cells_anchored_under(
    root: &Path,
    registry_dir: &Path,
    version: &str,
) -> Result<Vec<String>, ManifestError> {
    // An absent directory otherwise reads as a registry with no title, or as
    // titles with no anchor.
    for dir in [registry_dir, &crate::paths::fixtures_dir(root)] {
        std::fs::read_dir(dir).map_err(|source| ManifestError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    }
    let registry = TitleRegistry::scan_dir(registry_dir)?;
    let mut out = Vec::new();
    for title in registry.iter() {
        for cell in &title.matrix {
            if cell.key.fw != version {
                continue;
            }
            if crate::paths::boot_anchor_path(root, &title.content_id, &cell.key).is_file() {
                out.push(format!("{} {}", title.short_name, cell.key.label()));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "tests/uninstall_tests.rs"]
mod tests;
