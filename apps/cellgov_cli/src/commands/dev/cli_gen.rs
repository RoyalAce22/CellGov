//! `cellgov dev cli-gen` -- the command tree rendered as a reference
//! document.

use std::path::{Path, PathBuf};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::{carries_footer, command_tree, render_pages, Examples, Page};

const DEFAULT_OUTPUT: &str = "docs/cli";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev cli-gen",
    lines: &["cellgov dev cli-gen"],
};

/// `cellgov dev cli-gen`
#[derive(Debug, clap::Args)]
pub(crate) struct CliGenArgs {
    /// Directory to write the reference pages into.
    #[arg(long, value_name = "DIR")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for CliGenArgs {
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

pub(super) fn run(args: &CliGenArgs, _globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let output = resolve_output(args.output.as_deref())?;
    let pages = render_pages(&command_tree());
    write_pages(&output, &pages)?;
    println!(
        "cli-gen: wrote {} pages to {}",
        pages.len(),
        output.display()
    );
    Ok(CommandExitCode::SUCCESS)
}

/// Writes `pages` into `dir`.
/// For other Markdown files, it removes files with the generated footer and reports the rest on stderr.
///
/// # Errors
///
/// Returns an error if it cannot:
///
/// - create or list the directory
/// - write a new page
/// - read a candidate or remove an obsolete page
fn write_pages(dir: &Path, pages: &[Page]) -> Result<(), CommandError> {
    let fail = |what: &str, path: &Path, error: std::io::Error| {
        CommandError::failed(format!("cli-gen: {what} {}: {error}", path.display()))
    };
    std::fs::create_dir_all(dir).map_err(|e| fail("create", dir, e))?;
    for page in pages {
        let path = dir.join(&page.name);
        std::fs::write(&path, &page.body).map_err(|e| fail("write", &path, e))?;
    }
    let entries = std::fs::read_dir(dir).map_err(|e| fail("list", dir, e))?;
    for entry in entries {
        let path = entry.map_err(|e| fail("list", dir, e))?.path();
        let generated = path
            .file_name()
            .is_some_and(|name| pages.iter().any(|page| name == page.name.as_str()));
        if generated || path.extension().is_none_or(|ext| ext != "md") {
            continue;
        }
        let text = std::fs::read(&path).map_err(|e| fail("read", &path, e))?;
        if carries_footer(&text) {
            std::fs::remove_file(&path).map_err(|e| fail("remove", &path, e))?;
            println!("cli-gen: removed stale page {}", path.display());
        } else {
            eprintln!("cli-gen: kept {}: not a page cli-gen wrote", path.display());
        }
    }
    Ok(())
}

fn resolve_output(flag: Option<&Path>) -> Result<PathBuf, CommandError> {
    match flag {
        Some(p) if p.as_os_str().is_empty() => Err(CommandError::failed(
            "cli-gen: --output is empty; name the directory to write",
        )),
        Some(p) => Ok(p.to_path_buf()),
        None => Ok(PathBuf::from(DEFAULT_OUTPUT)),
    }
}
