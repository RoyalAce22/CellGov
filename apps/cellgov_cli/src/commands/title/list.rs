//! `cellgov title list`.

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::{BaseDoc, TitleListDoc};
use crate::cli::store::read::{emit, store_root, view};

use super::orphan::{orphan_notes, NO_MANIFEST};

pub(super) const EXAMPLES: Examples = Examples {
    path: "title list",
    lines: &["cellgov title list", "cellgov title list --format json"],
};

/// `cellgov title list`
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
    let doc = TitleListDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        titles: view.title_docs(),
    };
    emit(globals.format, root, &doc, || {
        print!("{}", render_title_list(&doc))
    })?;
    Ok(CommandExitCode::SUCCESS)
}

pub(super) fn render_title_list(doc: &TitleListDoc) -> String {
    if doc.titles.is_empty() {
        return format!("no title installed under {}\n", doc.store);
    }
    // The base column is wide enough for a version under its longer
    // key and for the no-version label, so neither pushes its row out
    // of line.
    let mut out = format!(
        "  {:<9}  {:<20}  {:<17}  UPDATES\n",
        "TITLE ID", "NAME", "BASE"
    );
    for title in &doc.titles {
        let updates = if title.updates.is_empty() {
            "--".to_string()
        } else {
            title
                .updates
                .iter()
                .map(|u| u.version.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        out.push_str(&format!(
            "  {:<9}  {:<20}  {:<17}  {updates}\n",
            title.title_id,
            title.short_name.as_deref().unwrap_or(NO_MANIFEST),
            title
                .base
                .as_ref()
                .map_or_else(|| "--".to_string(), BaseDoc::version_label),
        ));
    }
    for title in &doc.titles {
        for note in orphan_notes(title) {
            out.push_str(&format!("  {note}\n"));
        }
    }
    out
}
