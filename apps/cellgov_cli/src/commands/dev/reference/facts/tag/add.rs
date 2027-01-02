//! `cellgov dev ref facts tag add`.

use std::path::PathBuf;

use cellgov_facts_archive::Change;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;
use crate::commands::dev::reference::facts::input::one_line;
use crate::commands::dev::reference::facts::notes::TABLES_NOTE;
use crate::commands::dev::reference::facts::tables;
use crate::commands::dev::reference::query;

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev ref facts tag add",
    lines: &["cellgov dev ref facts tag add topic:lv1.area --description-file description.txt"],
};

/// `cellgov dev ref facts tag add`
#[derive(Debug, clap::Args)]
#[command(after_help = TABLES_NOTE)]
pub(crate) struct AddArgs {
    /// The tag, such as `topic:time_base`.
    pub tag: String,
    /// What the tag stands for.
    #[arg(
        long,
        value_name = "TEXT",
        required_unless_present = "description_file"
    )]
    pub description: Option<String>,
    /// Read the description from a file of one line, or from standard input (-).
    #[arg(long, value_name = "FILE", conflicts_with = "description")]
    pub description_file: Option<PathBuf>,
}

impl ReadsGlobals for AddArgs {
    fn globals_read(&self) -> GlobalsRead {
        query::GLOBALS_READ
    }
}

pub(super) fn run(args: &AddArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    let change = Change::AddTag {
        tag: args.tag.clone(),
        description: one_line(args.description.as_ref(), args.description_file.as_deref())?
            .unwrap_or_default(),
    };
    query::print(&tables::apply(query::reference_dir(), &change)?, globals)
}
