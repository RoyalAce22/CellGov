//! `cellgov dev ref facts`: the facts, their sources and their tags.

mod add;
mod check;
mod edit;
mod find;
mod input;
mod list;
mod notes;
mod show;
mod tables;
pub(crate) mod tag;
mod withdraw;

pub(crate) use tables::FactTablesError;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use tag::TagCommand;

/// `cellgov dev ref facts ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum FactsCommand {
    /// List facts that match all supplied filters.
    List(list::ListArgs),
    /// Show a fact with its citations, tags and replacement.
    Show(show::ShowArgs),
    /// Find facts at an address or overlapping an inclusive address range.
    Find(find::FindArgs),
    /// Add one fact with its citations and tags to the text tables.
    Add(Box<add::AddArgs>),
    /// Change the text, the columns, the citations or the tags of a fact.
    Edit(Box<edit::EditArgs>),
    /// Mark a wrong fact as withdrawn and name the live fact that replaces it.
    Withdraw(withdraw::WithdrawArgs),
    /// Add a tag that facts can then use.
    #[command(subcommand)]
    Tag(TagCommand),
    /// Check every row rule of the text tables.
    Check(check::CheckArgs),
}

pub(crate) const EXAMPLES: &[Examples] = &[
    list::EXAMPLES,
    show::EXAMPLES,
    find::EXAMPLES,
    add::EXAMPLES,
    edit::EXAMPLES,
    withdraw::EXAMPLES,
    check::EXAMPLES,
];

impl ReadsGlobals for FactsCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::List(args) => args.globals_read(),
            Self::Show(args) => args.globals_read(),
            Self::Find(args) => args.globals_read(),
            Self::Add(args) => args.globals_read(),
            Self::Edit(args) => args.globals_read(),
            Self::Withdraw(args) => args.globals_read(),
            Self::Tag(command) => command.globals_read(),
            Self::Check(args) => args.globals_read(),
        }
    }
}

pub(super) fn run(
    command: &FactsCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        FactsCommand::List(args) => list::run(args, globals),
        FactsCommand::Show(args) => show::run(args, globals),
        FactsCommand::Find(args) => find::run(args, globals),
        FactsCommand::Add(args) => add::run(args, globals),
        FactsCommand::Edit(args) => edit::run(args, globals),
        FactsCommand::Withdraw(args) => withdraw::run(args, globals),
        FactsCommand::Tag(command) => tag::run(command, globals),
        FactsCommand::Check(args) => check::run(args, globals),
    }
}
