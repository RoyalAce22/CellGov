//! `cellgov firmware show`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::{
    CoreOsDoc, FirmwareDoc, FirmwareListDoc, KERNEL_NOT_RECORDED, NO_RECORD,
};
use crate::cli::store::read::{emit, store_root, view};

pub(super) const EXAMPLES: Examples = Examples {
    path: "firmware show",
    lines: &["cellgov firmware show 4.93"],
};

/// `cellgov firmware show`
#[derive(Debug, clap::Args)]
pub(crate) struct ShowArgs {
    /// Version key of a `firmware/<key>/` entry.
    #[arg(id = "fw_version", value_name = "VERSION")]
    pub version: String,
}

impl ReadsGlobals for ShowArgs {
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

pub(super) fn run(args: &ShowArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let root = &store_root(globals.vfs_root.as_deref())?;
    let view = view(root)?;
    let entry = view.firmware_entry(&args.version)?;
    let doc = FirmwareListDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        firmware: vec![view.firmware_doc(entry)],
    };
    emit(globals.format, root, &doc, || {
        for entry in &doc.firmware {
            print!("{}", render_firmware_detail(entry));
        }
    })?;
    Ok(CommandExitCode::SUCCESS)
}

/// The `kernel` line of a firmware detail: where the kernel is, or why
/// there is none.
fn kernel_label(core_os: Option<&CoreOsDoc>) -> String {
    match core_os {
        Some(CoreOsDoc {
            kernel: Some(kernel),
            ..
        }) => format!(
            "{} (as stored, sha256 {})",
            kernel.path, kernel.stored_sha256
        ),
        Some(CoreOsDoc {
            omission: Some(why),
            ..
        }) => format!("not unpacked ({why})"),
        Some(_) => "not unpacked".to_string(),
        None => KERNEL_NOT_RECORDED.to_string(),
    }
}

pub(super) fn render_firmware_detail(entry: &FirmwareDoc) -> String {
    let mut out = format!("firmware {}\n", entry.version);
    out.push_str(&format!("  entry      {}\n", entry.entry_dir));
    out.push_str(&format!(
        "  record     {}\n",
        entry.record.as_deref().unwrap_or(NO_RECORD)
    ));
    out.push_str(&format!("  pup sha256 {}\n", entry.pup_sha256));
    if let Some(image) = &entry.image_version {
        out.push_str(&format!("  image      {image}\n"));
    }
    let modules = match (entry.modules, &entry.manifest_error) {
        (Some(n), _) => format!("{n} covered by firmware.toml"),
        (None, Some(why)) => format!("-- ({why})"),
        (None, None) => "-- (the mount holds no readable firmware.toml)".to_string(),
    };
    out.push_str(&format!("  modules    {modules}\n"));
    out.push_str(&format!(
        "  kernel     {}\n",
        kernel_label(entry.core_os.as_ref())
    ));
    if let Some(block) = entry.core_os.as_ref().filter(|b| !b.files.is_empty()) {
        out.push_str(&format!(
            "  core os    {} file(s) in the package table\n",
            block.files.len()
        ));
    }
    out
}

#[cfg(test)]
#[path = "tests/kernel_only_source_pup_tests.rs"]
mod kernel_only_source_pup_tests;
