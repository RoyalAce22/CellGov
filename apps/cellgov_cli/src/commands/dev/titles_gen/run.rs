//! Renders the whole output set and writes it to the output directory.

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};

use super::detail::{detail_page_path, DETAIL_DIR, INDEX_NAME};
use super::load::{load_title, SummaryLoadError};
use super::{detail, firmware, index};
use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::title::DEFAULT_TITLE_REGISTRY_DIR;
use cellgov_boot::manifest::{TitleManifest, TitleRegistry};

const DEFAULT_OUTPUT_DIR: &str = "docs/reference";

const FIRMWARE_FILE: &str = "firmware.md";

pub(crate) const EXAMPLES: Examples = Examples {
    path: "dev titles-gen",
    lines: &["cellgov dev titles-gen"],
};

/// `cellgov dev titles-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct TitlesGenArgs {
    /// Title registry directory.
    #[arg(long, value_name = "DIR")]
    pub registry: Option<String>,
    /// Cross-runner fixture directory.
    #[arg(long, value_name = "DIR")]
    pub fixtures_dir: Option<String>,
    /// Directory the generated documents are written under.
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<String>,
}

impl ReadsGlobals for TitlesGenArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::No,
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

/// One generated file, at a path relative to the output directory.
pub(crate) struct GeneratedDoc {
    pub(crate) path: PathBuf,
    pub(crate) body: String,
}

pub(crate) fn run(
    args: &TitlesGenArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let registry_dir = args
        .registry
        .clone()
        .unwrap_or_else(|| DEFAULT_TITLE_REGISTRY_DIR.to_string());
    let fixtures_dir = args
        .fixtures_dir
        .clone()
        .unwrap_or_else(|| crate::paths::DEFAULT_FIXTURES_DIR.to_string());
    let output_dir = args
        .output_dir
        .clone()
        .unwrap_or_else(|| DEFAULT_OUTPUT_DIR.to_string());
    // An empty path reads as the working directory, and this command
    // sweeps `<output-dir>/titles/` for pages to delete.
    if output_dir.is_empty() {
        return Err(CommandError::failed(
            "titles-gen: --output-dir is empty; name the directory the documents are written under",
        ));
    }

    let registry = TitleRegistry::scan_dir(Path::new(&registry_dir)).map_err(|error| {
        CommandError::failed(format!("titles-gen: scan {registry_dir}: {error}"))
    })?;

    let titles = registry.iter().count();
    let docs = render_docs(registry.iter(), Path::new(&fixtures_dir))
        .map_err(|error| CommandError::failed(format!("titles-gen: {error}")))?;

    let out = Path::new(&output_dir);
    for doc in &docs {
        let path = out.join(&doc.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| {
                CommandError::failed(format!("titles-gen: create {}: {error}", parent.display()))
            })?;
        }
        std::fs::write(&path, &doc.body).map_err(|error| {
            CommandError::failed(format!("titles-gen: write {}: {error}", path.display()))
        })?;
    }
    for orphan in orphaned_pages(out, &docs).map_err(|error| {
        CommandError::failed(format!(
            "titles-gen: list {}: {error}",
            out.join(DETAIL_DIR).display()
        ))
    })? {
        std::fs::remove_file(&orphan).map_err(|error| {
            CommandError::failed(format!("titles-gen: remove {}: {error}", orphan.display()))
        })?;
        println!(
            "titles-gen: removed {} (no title declares it)",
            orphan.display()
        );
    }
    println!(
        "titles-gen: wrote {} file(s) under {output_dir} ({titles} title(s))",
        docs.len(),
    );
    Ok(CommandExitCode::SUCCESS)
}

/// Render every file the generator owns: the title index, the firmware
/// page, then one page per title in `content_id`-ascending order.
///
/// [`run`] and the committed-doc drift gate both call this, so the
/// gate checks the bytes and the file set the generator writes.
///
/// # Errors
///
/// [`SummaryLoadError`] in these cases:
///
/// - A committed artifact of a title cannot be read.
/// - An artifact disagrees with the cell that it sits in.
/// - An artifact names a cell that the manifest does not declare.
/// - A value is unsafe for a page name or for a table.
pub(crate) fn render_docs<'a>(
    titles: impl IntoIterator<Item = &'a TitleManifest>,
    fixtures: &Path,
) -> Result<Vec<GeneratedDoc>, SummaryLoadError> {
    let titles = index::sort_by_content_id(titles);
    let loaded = titles
        .iter()
        .map(|t| load_title(t, fixtures))
        .collect::<Result<Vec<_>, _>>()?;
    validate_render_inputs(&loaded)?;

    let mut out = vec![
        GeneratedDoc {
            path: PathBuf::from(DETAIL_DIR).join(INDEX_NAME),
            body: index::render(&loaded),
        },
        GeneratedDoc {
            path: PathBuf::from(FIRMWARE_FILE),
            body: firmware::render(&loaded),
        },
    ];
    out.extend(loaded.iter().map(|d| GeneratedDoc {
        path: detail_page_path(&d.title.content_id),
        body: detail::render(d),
    }));
    Ok(out)
}

fn validate_render_inputs(docs: &[super::load::TitleDocs<'_>]) -> Result<(), SummaryLoadError> {
    for doc in docs {
        let title = doc.title;
        if !detail::page_name_safe(&title.content_id) {
            return Err(SummaryLoadError::UnsafePageName {
                content_id: title.content_id.clone(),
            });
        }
        for (field, value) in [
            (
                "title manifest field `content_id`",
                title.content_id.as_str(),
            ),
            (
                "title manifest field `display_name`",
                title.display_name.as_str(),
            ),
            ("title manifest field `developer`", title.developer.as_str()),
            ("title manifest field `engine`", title.engine.as_str()),
        ] {
            ensure_table_safe(field, value)?;
        }
        for cell in &doc.cells {
            ensure_table_safe("the cell's label", &cell.key.label())?;
            if let Some(game_ver) = &cell.key.game_ver {
                ensure_table_safe("the cell's game version", game_ver)?;
            }
            ensure_table_safe("the grid cell for this title", &cell.result.token())?;
            let (checkpoint, _, _, convergence, byte_parity) = index::data_cells(&cell.artifacts);
            ensure_table_safe("the cell's checkpoint", &checkpoint)?;
            ensure_table_safe("the cell's convergence", &convergence)?;
            ensure_table_safe("the cell's byte parity", &byte_parity)?;
        }
    }
    Ok(())
}

fn ensure_table_safe(field: &str, value: &str) -> Result<(), SummaryLoadError> {
    if index::table_safe(value) {
        Ok(())
    } else {
        Err(SummaryLoadError::UnsafeTableText {
            field: field.to_string(),
            value: value.to_string(),
        })
    }
}

/// Lists unclaimed Markdown pages in the detail directory.
///
/// On a case-insensitive filesystem, compare resolved paths to avoid deleting a current page.
///
/// # Errors
///
/// Returns an error if a directory entry or the directory listing cannot be read.
/// A missing directory yields no orphans.
fn orphaned_pages(out: &Path, docs: &[GeneratedDoc]) -> Result<Vec<PathBuf>, io::Error> {
    let dir = out.join(DETAIL_DIR);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let owned: BTreeSet<PathBuf> = docs.iter().map(|d| resolved(&out.join(&d.path))).collect();
    let mut orphans = Vec::new();
    for entry in entries {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "md") && !owned.contains(&resolved(&path)) {
            orphans.push(path);
        }
    }
    orphans.sort();
    Ok(orphans)
}

/// The file `path` resolves to, or `path` itself when it names no
/// file.
fn resolved(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
#[path = "tests/run_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/resolution_tests.rs"]
mod resolution_tests;
