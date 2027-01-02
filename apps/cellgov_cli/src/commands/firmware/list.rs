//! `cellgov firmware list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::{FirmwareDoc, FirmwareListDoc};
use crate::cli::store::read::{emit, store_root, view};

pub(super) const EXAMPLES: Examples = Examples {
    path: "firmware list",
    lines: &[
        "cellgov firmware list",
        "cellgov firmware list --format json",
    ],
};

/// `cellgov firmware list`
#[derive(Debug, clap::Args)]
pub(crate) struct ListArgs {}

impl ReadsGlobals for ListArgs {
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

pub(super) fn run(_args: &ListArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let root = &store_root(globals.vfs_root.as_deref())?;
    let view = view(root)?;
    let doc = FirmwareListDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        firmware: view.firmware_docs(),
    };
    emit(globals.format, root, &doc, || {
        print!("{}", render_firmware_list(&doc))
    })?;
    Ok(CommandExitCode::SUCCESS)
}

pub(super) fn render_firmware_list(doc: &FirmwareListDoc) -> String {
    if doc.firmware.is_empty() {
        return format!("no firmware installed under {}\n", doc.store);
    }
    let mut out = String::from("  VERSION  MODULES  KERNEL  IMAGE\n");
    for entry in &doc.firmware {
        out.push_str(&format!(
            "  {:<7}  {:>7}  {:<6}  {}\n",
            entry.version,
            entry
                .modules
                .map_or_else(|| "--".to_string(), |n| n.to_string()),
            if has_kernel(entry) { "yes" } else { "--" },
            entry.image_version.as_deref().unwrap_or("--"),
        ));
    }
    out
}

fn has_kernel(entry: &FirmwareDoc) -> bool {
    entry
        .core_os
        .as_ref()
        .is_some_and(|block| block.kernel.is_some())
}
