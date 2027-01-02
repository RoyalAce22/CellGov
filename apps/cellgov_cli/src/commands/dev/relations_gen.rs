//! `cellgov dev relations-gen` -- the SPU sequence-relation catalog
//! written as a reference.

use std::path::PathBuf;

use cellgov_fuzz::spu::{relation_catalog, CATALOG_JSON, CATALOG_MARKDOWN};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

const DEFAULT_OUTPUT_DIR: &str = "docs/reference/spu";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev relations-gen",
    lines: &["cellgov dev relations-gen"],
};

/// `cellgov dev relations-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct RelationsGenArgs {
    /// Directory that receives the catalog's Markdown and JSON files.
    #[arg(long, value_name = "DIR")]
    pub output_dir: Option<PathBuf>,
}

impl ReadsGlobals for RelationsGenArgs {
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

pub(super) fn run(
    args: &RelationsGenArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    let dir = match args.output_dir.as_deref() {
        Some(dir) if dir.as_os_str().is_empty() => return Err(CommandError::failed(
            "relations-gen: --output-dir is empty; name the directory the catalog is written under",
        )),
        Some(dir) => dir.to_path_buf(),
        None => PathBuf::from(DEFAULT_OUTPUT_DIR),
    };
    let catalog = relation_catalog()
        .map_err(|error| CommandError::failed(format!("relations-gen: {error}")))?;
    for (name, body) in [
        (CATALOG_MARKDOWN, &catalog.markdown),
        (CATALOG_JSON, &catalog.json),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, body).map_err(|error| {
            CommandError::failed(format!("relations-gen: write {}: {error}", path.display()))
        })?;
        println!("relations-gen: wrote {}", path.display());
    }
    Ok(CommandExitCode::SUCCESS)
}
