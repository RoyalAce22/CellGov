//! `cellgov dev completions` -- the command tree rendered as shell
//! scripts.

use std::io::Write;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::{command_tree, Examples};

/// Where each shell reads a completion script from, and the outcome
/// `dev completions` has beyond the shared 0-5 contract.
const COMPLETIONS_INSTALL_NOTE: &str = "\
The script goes to stdout; redirect it to where the shell reads it:

  bash  cellgov dev completions bash > ~/.local/share/bash-completion/completions/cellgov
  zsh   cellgov dev completions zsh > \"${fpath[1]}/_cellgov\"
  pwsh  cellgov dev completions pwsh >> $PROFILE

Exit codes particular to this command:
  141  stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev completions",
    lines: &[
        "cellgov dev completions bash",
        "cellgov dev completions pwsh",
    ],
};

/// `cellgov dev completions`
#[derive(Debug, clap::Args)]
#[command(after_help = COMPLETIONS_INSTALL_NOTE)]
pub(crate) struct CompletionsArgs {
    /// Shell the script is written for.
    #[arg(value_name = "SHELL", value_enum)]
    pub shell: CompletionShell,
}

/// The shells `dev completions` writes a script for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub(crate) enum CompletionShell {
    Bash,
    Zsh,
    Pwsh,
}

impl ReadsGlobals for CompletionsArgs {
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
    args: &CompletionsArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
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
#[path = "tests/completions_tests.rs"]
mod tests;
