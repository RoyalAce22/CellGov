//! `cellgov title uninstall`.
//! The command prints the removal plan before it asks for confirmation.

use cellgov_install::game_uninstall::{self, UninstallScope};

use crate::cli::confirm::confirm;
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::report_rename_retries;
use crate::commands::store_args::{VfsOutput, DRY_RUN};

pub(super) const EXAMPLES: Examples = Examples {
    path: "title uninstall",
    lines: &[
        "cellgov title uninstall NPUA80001 --all --dry-run",
        "cellgov title uninstall NPUA80068 --ver 1.02",
    ],
};

/// `cellgov title uninstall`
///
/// Without a scope flag the title id names its base alone, which is
/// refused while updates are installed.
#[derive(Debug, clap::Args)]
pub(crate) struct UninstallArgs {
    /// Title id to remove.
    #[arg(value_name = "TITLE_ID")]
    pub title_id: String,
    /// Remove one version alone: `base`, or an update version key.
    #[arg(long, value_name = "V", conflicts_with_all = ["updates", "all"])]
    pub ver: Option<String>,
    /// Remove every installed update, keeping the base.
    #[arg(long, conflicts_with = "all")]
    pub updates: bool,
    /// Remove every update and the base.
    #[arg(long)]
    pub all: bool,
    /// Re-hash the live tree against the install record first.
    #[arg(long)]
    pub verify: bool,
    /// Leave the RAP in exdata; another title may share it.
    #[arg(long)]
    pub keep_rap: bool,
    /// Remove even when `--verify` finds a modified tree.
    #[arg(long)]
    pub force: bool,
    /// Print the removal plan and stop.
    #[arg(long)]
    pub dry_run: bool,
    #[command(flatten)]
    pub output: VfsOutput,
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

impl UninstallArgs {
    /// Resolves the uninstall scope, with the base as the default.
    ///
    /// If callers set conflicting scope flags directly, the command exits with a usage error.
    fn scope(&self) -> UninstallScope {
        match (&self.ver, self.updates, self.all) {
            (Some(v), false, false) if v == cellgov_boot::manifest::BASE_GAME_VER => {
                UninstallScope::Base
            }
            (Some(v), false, false) => UninstallScope::Update(v.clone()),
            (None, true, false) => UninstallScope::Updates,
            (None, false, true) => UninstallScope::All,
            (None, false, false) => UninstallScope::Base,
            _ => crate::cli::parse::die_usage(
                "--ver, --updates and --all each name a different scope; pass one of them",
            ),
        }
    }
}

pub(super) fn run(
    args: &UninstallArgs,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let store = &args.output.store_root(globals.vfs_root.as_deref())?;
    let scope = args.scope();
    let plan = game_uninstall::plan(&args.title_id, store, &scope)
        .map_err(|error| CommandError::failed(format!("uninstall failed: {error}")))?;

    if plan.entries.is_empty() {
        // An empty plan means `--updates` found no update on a title
        // whose base is installed; the plan refuses a title with no
        // record at all.
        println!(
            "cellgov: title {} has no entry this scope names; nothing to remove",
            plan.title_id
        );
        return Ok(CommandExitCode::SUCCESS);
    }

    println!("cellgov: uninstall {} would remove", plan.title_id);
    for entry in &plan.entries {
        // The tree goes whole, so the recorded count is a floor on
        // what the removal takes.
        println!(
            "  {} -- {} removed whole, holding {} recorded file(s)",
            entry.version,
            entry.tree_dir.display(),
            entry.recorded_files
        );
        println!("     record {}", entry.record_path.display());
    }
    match (&plan.rap, args.keep_rap) {
        (Some(rap), false) => println!("  RAP {}", rap.display()),
        (Some(rap), true) => println!("  RAP {} (kept: --keep-rap)", rap.display()),
        (None, _) => {}
    }
    if !plan.kept_updates.is_empty() {
        println!("  keeping update(s) {}", plan.kept_updates.join(", "));
    }
    if args.dry_run {
        println!("  --dry-run: nothing was removed");
        return Ok(CommandExitCode::SUCCESS);
    }
    if !confirm(
        &format!(
            "remove {} entry/entries of {} whole, holding {} recorded file(s)?",
            plan.entries.len(),
            plan.title_id,
            plan.recorded_files()
        ),
        globals.answers(),
        DRY_RUN,
    ) {
        println!("cellgov: nothing was removed");
        return Ok(CommandExitCode::SUCCESS);
    }

    let opts = game_uninstall::UninstallOptions {
        verify: args.verify,
        keep_rap: args.keep_rap,
        force: args.force,
    };
    let outcome = game_uninstall::execute(&plan, opts)
        .map_err(|error| CommandError::failed(format!("uninstall failed: {error}")))?;

    println!("cellgov: uninstalled {}", outcome.title_id);
    for entry in &outcome.removed {
        println!(
            "  removed {} tree {}",
            entry.version,
            entry.tree_removed.display()
        );
        println!("  removed record {}", entry.record_removed.display());
    }
    if let Some(rap) = &outcome.rap_removed {
        println!("  removed RAP {}", rap.display());
    }
    if let Some(n) = outcome.files_verified {
        println!("  verified {n} files against the record before removal");
    }
    if let Some(n) = outcome.files_diverged {
        if n > 0 {
            eprintln!("  --force overrode {n} recorded files that were missing or modified");
        }
    }
    report_rename_retries(outcome.rename_retries);
    Ok(CommandExitCode::SUCCESS)
}

#[cfg(test)]
#[path = "tests/uninstall_tests.rs"]
mod tests;
