//! The help layout, and the walk that attaches each command's examples.

use clap::CommandFactory;

use super::examples;

/// Help layout for a command that leads with examples.
const HELP_TEMPLATE: &str = "\
{about-with-newline}
{usage-heading} {usage}

{before-help}{all-args}{after-help}";

/// The command tree, with each documented command's examples attached.
pub(crate) fn command_tree() -> clap::Command {
    decorate(crate::cli::parse::Cli::command(), "")
}

/// Attaches examples before clap builds its own `help` subcommand.
/// Pass the space-separated command path below `cellgov` as `path`.
fn decorate(cmd: clap::Command, path: &str) -> clap::Command {
    let mut cmd = match examples::lines_for(path) {
        Some(lines) => cmd
            .before_help(examples::block(lines))
            .help_template(HELP_TEMPLATE),
        None => cmd,
    };
    let names: Vec<String> = cmd
        .get_subcommands()
        .map(|sub| sub.get_name().to_string())
        .collect();
    for name in names {
        let child = match path {
            "" => name.clone(),
            _ => format!("{path} {name}"),
        };
        cmd = cmd.mut_subcommand(&name, |sub| decorate(sub, &child));
    }
    cmd
}
