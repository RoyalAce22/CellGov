//! `cellgov dev cli-gen` and `cellgov dev completions` -- the command
//! tree rendered as a reference document and as shell scripts.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::exit::{CommandError, CommandExitCode};
use super::exit_codes;
use super::parse::{CliGenArgs, CompletionShell, CompletionsArgs};
use super::reference::{carries_footer, command_tree, render_pages, Page};

const DEFAULT_OUTPUT: &str = "docs/cli";

pub(crate) fn run(args: &CliGenArgs) -> Result<(), CommandError> {
    let output = resolve_output(args.output.as_deref())?;
    let pages = render_pages(&command_tree());
    write_pages(&output, &pages)?;
    println!(
        "cli-gen: wrote {} pages to {}",
        pages.len(),
        output.display()
    );
    Ok(())
}

/// Writes `pages` into `dir`, then removes each other `.md` page that an
/// earlier run wrote there.
///
/// A page that a renamed or removed command left behind would otherwise
/// stay in the reference. Only a file that carries the generated footer
/// is such a page: `--output` can name any directory, and an `.md` file
/// that the generator did not write is kept and named on stderr.
///
/// # Errors
///
/// Returns an error if the directory fails to create or list, or a page
/// fails to write, read, or remove.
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

pub(crate) fn completions(args: &CompletionsArgs) -> Result<CommandExitCode, CommandError> {
    // This command generates in memory because `clap_complete::generate`
    // panics if the stdout write fails.
    let mut script = Vec::new();
    clap_complete::generate(
        generator(args.shell),
        &mut command_tree(),
        "cellgov",
        &mut script,
    );
    write_stdout(&script)
}

/// Preserves the closed-pipe status for a downstream reader.
///
/// # Errors
///
/// Returns an error if stdout fails for a reason other than a closed pipe.
fn write_stdout(body: &[u8]) -> Result<CommandExitCode, CommandError> {
    let mut out = std::io::stdout().lock();
    write_body(&mut out, body)
}

fn write_body(mut out: impl Write, body: &[u8]) -> Result<CommandExitCode, CommandError> {
    match out.write_all(body).and_then(|()| out.flush()) {
        Ok(()) => Ok(CommandExitCode::SUCCESS),
        // The shared contract treats a closed stdout pipe as an
        // outcome, not a diagnostic.
        Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
            Ok(CommandExitCode::new(exit_codes::BROKEN_PIPE))
        }
        Err(error) => Err(CommandError::failed(format!(
            "completions: stdout write: {error}"
        ))),
    }
}

pub(crate) fn generator(shell: CompletionShell) -> clap_complete::Shell {
    match shell {
        CompletionShell::Bash => clap_complete::Shell::Bash,
        CompletionShell::Zsh => clap_complete::Shell::Zsh,
        CompletionShell::Pwsh => clap_complete::Shell::PowerShell,
    }
}

#[cfg(test)]
#[path = "tests/cli_gen_tests.rs"]
mod tests;
