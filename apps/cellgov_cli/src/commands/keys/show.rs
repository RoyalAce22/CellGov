//! `cellgov keys show`.

use std::path::{Path, PathBuf};

use cellgov_install::keys::{KeyVault, SelfClass, Slot};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::store_args::VfsOutput;

/// The outcomes `keys show` has beyond the shared 0-5 contract.
const EXIT_CODES: &str = "Exit codes particular to this command:
  40  the vault loaded, but a decrypt path would find a key missing";

/// Exit status of `keys show` when a decrypt path would find a key
/// missing.
const EXIT_KEYS_INCOMPLETE: i32 = exit_codes::command_specific(40);

pub(super) const EXAMPLES: Examples = Examples {
    path: "keys show",
    lines: &["cellgov keys show"],
};

/// `cellgov keys show`
#[derive(Debug, clap::Args)]
#[command(after_help = EXIT_CODES)]
pub(crate) struct ShowArgs {
    /// Read this vault instead of the configured one.
    #[arg(value_name = "PATH", conflicts_with = "output")]
    pub path: Option<PathBuf>,
    #[command(flatten)]
    pub output: VfsOutput,
}

impl ReadsGlobals for ShowArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::unless(self.path.is_some(), &["<PATH>"]),
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(args: &ShowArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let location = match &args.path {
        Some(p) => p.clone(),
        None => {
            let store = args.output.store_root(globals.vfs_root.as_deref())?;
            KeyVault::locate_from(std::env::var_os(crate::env_vars::KEYS), &store)
                .map_err(|error| CommandError::failed(error.to_string()))?
        }
    };
    let vault = KeyVault::load_from_path(&location)
        .map_err(|error| CommandError::failed(error.to_string()))?;
    print!("{}", render_inventory(&location, &vault));
    if !vault.missing_for_decrypt().is_empty() {
        return Ok(CommandExitCode::new(EXIT_KEYS_INCOMPLETE));
    }
    Ok(CommandExitCode::SUCCESS)
}

fn render_inventory(location: &Path, vault: &KeyVault) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("key vault: {}", location.display()));
    lines.push(format!("  sources: {} file(s)", vault.sources().len()));
    for slot in Slot::ALL {
        lines.push(match vault.slot_provenance(slot) {
            Some(at) => format!("  {}: {} bytes, from {at}", slot.name(), slot.byte_len()),
            None => format!("  {}: missing", slot.name()),
        });
    }
    let scepkg = vault.scepkg_keys().map(Iterator::count).unwrap_or(0);
    lines.push(format!("  scepkg: {scepkg} keyset(s)"));
    for class in SelfClass::ALL {
        let labels = vault.labels(class);
        let labeled = if labels.is_empty() {
            "(none)".to_string()
        } else {
            labels.join(", ")
        };
        lines.push(format!(
            "  {class}: {} {labeled}, {} unlabeled",
            class.label_kind(),
            vault.unlabeled_count(class)
        ));
    }
    if !vault.ignored().is_empty() {
        lines.push("  set aside:".to_string());
        for ignored in vault.ignored() {
            lines.push(format!("    {}: {}", ignored.at, ignored.reason));
        }
    }
    let missing = vault.missing_for_decrypt();
    if missing.is_empty() {
        lines.push("  decrypt paths: ready".to_string());
    } else {
        lines.push(format!("  missing for decrypt: {}", missing.join(", ")));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    out
}

#[cfg(test)]
#[path = "tests/show_tests.rs"]
mod tests;
