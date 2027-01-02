//! Command-line parsing and exit handling.

use clap::FromArgMatches;

use super::globals::global_refusal;
use super::tree::Cli;

/// Print `msg` to stderr and exit with the usage status.
pub(crate) fn die_usage(msg: &str) -> ! {
    eprintln!("{msg}");
    std::process::exit(crate::cli::exit_codes::USAGE)
}

/// Parse `argv` into the command tree.
///
/// - On a usage error, the process exits with [`crate::cli::exit_codes::USAGE`].
/// - `--help` and `--version` print their text and exit 0.
pub(crate) fn parse_or_exit(argv: &[String]) -> Cli {
    let (cli, path) = match parse_with_path(argv) {
        Ok(parsed) => parsed,
        Err(e) => e.exit(),
    };
    if let Some(refusal) = global_refusal(&cli) {
        die_usage(&refusal.text(&path));
    }
    cli
}

/// Parse `argv` against the tree that carries each command's examples, so
/// `--help` and the `docs/cli/` pages show the same invocations.
///
/// Returns the command and its path below `cellgov`, as it was typed.
pub(crate) fn parse_with_path(argv: &[String]) -> Result<(Cli, String), clap::Error> {
    let matches = crate::cli::reference::command_tree().try_get_matches_from(argv)?;
    // `Cli::from_arg_matches` omits the usage line and help hint from its errors.
    let cli = Cli::from_arg_matches(&matches)
        .map_err(|e| e.format(&mut crate::cli::reference::command_tree()))?;
    Ok((cli, command_path(&matches)))
}

#[cfg(test)]
pub(crate) fn try_parse(argv: &[String]) -> Result<Cli, clap::Error> {
    parse_with_path(argv).map(|(cli, _)| cli)
}

/// The names of the subcommands in `matches`, outermost first.
fn command_path(matches: &clap::ArgMatches) -> String {
    let mut names = Vec::new();
    let mut at = matches;
    while let Some((name, below)) = at.subcommand() {
        names.push(name);
        at = below;
    }
    names.join(" ")
}
