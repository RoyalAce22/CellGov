//! `cellgov title show`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::{TitleDoc, TitleListDoc, NO_RECORD};
use crate::cli::store::read::{emit, store_root, view};

use super::orphan::{orphan_notes, NO_MANIFEST};

pub(super) const EXAMPLES: Examples = Examples {
    path: "title show",
    lines: &["cellgov title show NPUA80001"],
};

/// `cellgov title show`
#[derive(Debug, clap::Args)]
pub(crate) struct ShowArgs {
    /// Title id of a store entry.
    #[arg(value_name = "TITLE_ID")]
    pub title_id: String,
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
    let entry = view.title_entry(&args.title_id)?;
    let doc = TitleListDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        titles: vec![view.title_doc(entry)],
    };
    emit(globals.format, root, &doc, || {
        for title in &doc.titles {
            print!("{}", render_title_detail(title));
        }
    })?;
    Ok(CommandExitCode::SUCCESS)
}

pub(super) fn render_title_detail(title: &TitleDoc) -> String {
    let mut out = format!(
        "title {}  {}\n",
        title.title_id,
        title.display_name.as_deref().unwrap_or(NO_MANIFEST)
    );
    match &title.base {
        Some(base) => {
            out.push_str(&format!(
                "  base       {} ({}, {} tree)\n",
                base.version_label(),
                base.distribution,
                base.tree
            ));
            if let Some(why) = &base.param_sfo_error {
                out.push_str(&format!("  param.sfo  {why}\n"));
            }
            out.push_str(&format!("  dir        {}\n", base.dir));
            out.push_str(&format!(
                "  record     {}\n",
                base.record.as_deref().unwrap_or(NO_RECORD)
            ));
            out.push_str(&format!("  source     {}\n", base.source_sha256));
            if let Some(v) = &base.system_ver {
                out.push_str(&format!("  needs fw   {v}\n"));
            }
            if let Some(v) = &base.shipped_firmware {
                out.push_str(&format!("  ships fw   {v}\n"));
            }
        }
        None => out.push_str("  base       -- (not installed)\n"),
    }
    for update in &title.updates {
        out.push_str(&format!("  update {}\n", update.version_label()));
        if let Some(why) = &update.param_sfo_error {
            out.push_str(&format!("    param.sfo {why}\n"));
        }
        out.push_str(&format!("    dir      {}\n", update.dir));
        out.push_str(&format!(
            "    record   {}\n",
            update.record.as_deref().unwrap_or(NO_RECORD)
        ));
        out.push_str(&format!("    source   {}\n", update.source_sha256));
        if let Some(v) = &update.system_ver {
            out.push_str(&format!("    needs fw {v}\n"));
        }
        if let Some(min) = &update.min_system_ver {
            out.push_str(&format!("    min fw   {min}\n"));
        }
    }
    if !title.anchors.is_empty() {
        out.push_str("  cells\n");
        for cell in &title.anchors {
            out.push_str(&format!(
                "    fw {} x {}  {}{}{}\n",
                cell.fw,
                cell.game_ver.as_deref().unwrap_or("--"),
                if cell.recorded {
                    "recorded"
                } else {
                    "no anchor"
                },
                if cell.reference { ", reference" } else { "" },
                if cell.installed {
                    ""
                } else {
                    ", not installed here"
                },
            ));
        }
    }
    for note in orphan_notes(title) {
        out.push_str(&format!("  {note}\n"));
    }
    out
}

#[cfg(test)]
#[path = "tests/shipped_firmware_tests.rs"]
mod shipped_firmware_tests;
