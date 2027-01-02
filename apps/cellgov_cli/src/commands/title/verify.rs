//! `cellgov title verify`.

use std::path::Path;

use cellgov_boot::manifest::BASE_GAME_VER;
use cellgov_install::store::{
    render_installed, verify_record_tree, Artifact, Divergence, DivergenceKind, InstallRecord,
    RecordLoadError, StoreLayout, TitleId, VersionKey,
};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::cli::store::read::model::{DivergenceDoc, VerifiedEntryDoc, VerifyDoc};
use crate::cli::store::read::{finish_verify, store_root, view, StoreView};
use crate::commands::store_args::VERIFY_EXIT_CODES;

pub(super) const EXAMPLES: Examples = Examples {
    path: "title verify",
    lines: &[
        "cellgov title verify NPUA80001",
        "cellgov title verify NPUA80068 --ver 1.02",
    ],
};

/// `cellgov title verify`
#[derive(Debug, clap::Args)]
#[command(after_help = VERIFY_EXIT_CODES)]
pub(crate) struct VerifyArgs {
    /// Title id of a store entry.
    #[arg(value_name = "TITLE_ID")]
    pub title_id: String,
    /// Check this version alone: `base`, or an update version key.
    #[arg(long, value_name = "V")]
    pub ver: Option<String>,
}

impl ReadsGlobals for VerifyArgs {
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

pub(super) fn run(args: &VerifyArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let root = &store_root(globals.vfs_root.as_deref())?;
    let title_id = args.title_id.as_str();
    let view = view(root)?;
    let entry = view.title_entry(title_id)?;
    let key = TitleId::new(title_id)
        .map_err(|error| CommandError::failed(format!("title verify {title_id}: {error}")))?;

    // Which entries the run covers: everything installed, or the one
    // version `--ver` names.
    let mut wanted: Vec<(String, Artifact)> = Vec::new();
    match args.ver.as_deref() {
        None => {
            if entry.base.is_some() {
                wanted.push((
                    BASE_GAME_VER.to_string(),
                    Artifact::TitleBase {
                        title_id: key.clone(),
                    },
                ));
            }
            for version in entry.updates.keys() {
                wanted.push((version.clone(), update_artifact(&key, version)?));
            }
        }
        Some(BASE_GAME_VER) => {
            if entry.base.is_none() {
                return Err(CommandError::failed(format!(
                    "title {title_id} has no base installed; installed: {}",
                    render_installed(&entry.candidates())
                )));
            }
            wanted.push((
                BASE_GAME_VER.to_string(),
                Artifact::TitleBase {
                    title_id: key.clone(),
                },
            ));
        }
        Some(version) => {
            if !entry.updates.contains_key(version) {
                return Err(CommandError::failed(format!(
                    "title {title_id} has no version {version:?} installed; installed: {}",
                    render_installed(&entry.candidates())
                )));
            }
            wanted.push((version.to_string(), update_artifact(&key, version)?));
        }
    }
    if wanted.is_empty() {
        return Err(CommandError::failed(format!(
            "title {title_id} has a records directory but no installed entry to verify"
        )));
    }

    let layout = StoreLayout::new(root);
    let live_rap_dir = layout.live_exdata_dir();
    let mut entries = Vec::with_capacity(wanted.len());
    for (label, artifact) in &wanted {
        let record_path = layout.record_path(artifact);
        let record = load_record(&record_path)?;
        let tree_dir = layout.resolve_store_path(&record.artifact.store_path);
        let rap = record.rap.as_ref().map(|r| live_rap_dir.join(&r.filename));
        let report = verify_record_tree(&tree_dir, rap.as_deref(), &record)
            .map_err(|error| CommandError::failed(format!("title verify {title_id}: {error}")))?;
        entries.push(VerifiedEntryDoc {
            entry: label.clone(),
            matched: report.matched,
            divergences: report
                .divergences
                .iter()
                .map(|d| divergence_doc(&view, d))
                .collect(),
            kernel_omission: None,
            hypervisor_omission: None,
        });
    }

    let doc = VerifyDoc {
        format_version: view.format_version(),
        store: view.store_label(),
        store_moved: view.store_moved(),
        subject: title_id.to_string(),
        clean: entries.iter().all(|e| e.divergences.is_empty()),
        entries,
    };
    finish_verify(root, &doc, globals.format, &format!("title {title_id}"))
}

fn update_artifact(title_id: &TitleId, version: &str) -> Result<Artifact, CommandError> {
    Ok(Artifact::TitleUpdate {
        title_id: title_id.clone(),
        // The version came from a record filed under this key, so the
        // store already accepted it as a directory name.
        version: VersionKey::new(version).map_err(|error| {
            CommandError::failed(format!("installed update version {version:?}: {error}"))
        })?,
    })
}

fn load_record(path: &Path) -> Result<InstallRecord, CommandError> {
    InstallRecord::read(path).map_err(|error| match error {
        RecordLoadError::Read { path, source } => {
            CommandError::failed(format!("read install record {}: {source}", path.display()))
        }
        RecordLoadError::Parse { path, source } => {
            CommandError::failed(format!("install record {}: {source}", path.display()))
        }
    })
}

fn divergence_doc(view: &StoreView, d: &Divergence) -> DivergenceDoc {
    match &d.kind {
        DivergenceKind::Missing => DivergenceDoc {
            path: view.rel(&d.path),
            kind: "missing".to_string(),
            expected: None,
            found: None,
            reason: None,
        },
        DivergenceKind::Modified { expected, found } => DivergenceDoc {
            path: view.rel(&d.path),
            kind: "modified".to_string(),
            expected: Some(expected.to_hex()),
            found: Some(found.to_hex()),
            reason: None,
        },
    }
}

#[cfg(test)]
#[path = "tests/verify_tests.rs"]
mod tests;
