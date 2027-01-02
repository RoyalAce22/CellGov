//! How `title list` and `title show` flag a title that nothing declares or
//! that the store holds only part of.

use crate::cli::store::read::model::TitleDoc;

/// The label a title renders under when no registry manifest names it.
pub(super) const NO_MANIFEST: &str = "<no manifest>";

/// The lines flagging a title the store holds only part of, or that no
/// registry manifest names.
pub(super) fn orphan_notes(title: &TitleDoc) -> Vec<String> {
    let mut out = Vec::new();
    if title.short_name.is_none() {
        out.push(format!(
            "{}: orphan -- no {}/*.toml declares this title, so no cell names it",
            title.title_id,
            crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR
        ));
    }
    if title.base.is_none() && !title.updates.is_empty() {
        out.push(format!(
            "{}: orphan -- {} update(s) installed with no base to patch",
            title.title_id,
            title.updates.len()
        ));
    }
    out
}
