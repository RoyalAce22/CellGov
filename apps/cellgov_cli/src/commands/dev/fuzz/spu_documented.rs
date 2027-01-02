//! `dev fuzz spu-documented`: generate the SPU floating-point list the
//! documents define, replay it, and optionally write it.

use std::fmt::Write as _;
use std::path::PathBuf;

use clap::Args;

use cellgov_fuzz::spu_documented::{
    documented_vectors, render, replay_documented, DocumentedReplay,
};

use super::error::FuzzCliError;
use super::host::write_stdout;
use crate::cli::exit::CommandExitCode;
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz spu-documented` has beyond the shared 0-5 contract.
const SPU_DOCUMENTED_EXIT_CODES: &str = "Exit codes particular to this command:
  1   CellGov differs from a component the documents fix, or a vector's
      instructions did not all run; also the shared failed-operation
      status when --output could not be written
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz spu-documented",
    lines: &["cellgov dev fuzz spu-documented --output target/spu_documented.jsonl"],
};

/// Where to write the documented floating-point list.
#[derive(Debug, Args)]
#[command(after_help = SPU_DOCUMENTED_EXIT_CODES)]
pub(crate) struct FuzzSpuDocumentedArgs {
    /// Write the list here as JSON lines, one vector per line.
    #[arg(long, value_name = "PATH")]
    pub output: Option<PathBuf>,
}

impl ReadsGlobals for FuzzSpuDocumentedArgs {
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

/// Writes the list when `--output` names a path, replays it, and prints the report.
///
/// The exit code is `FAILED` when a component differs or a vector stops.
pub(super) fn run(
    args: &FuzzSpuDocumentedArgs,
    _globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let vectors = documented_vectors();
    if let Some(path) = &args.output {
        std::fs::write(path, render(&vectors)?).map_err(|source| FuzzCliError::Write {
            path: path.clone(),
            source,
        })?;
    }
    let replay = replay_documented(&vectors);
    write_stdout(&render_spu_documented(&replay))?;
    Ok(if replay.is_clean() {
        CommandExitCode::SUCCESS
    } else {
        CommandExitCode::new(exit_codes::FAILED)
    })
}

/// The report: one line per difference, one per stopped vector, then the summary.
///
/// The summary carries the undefined count of each question.
pub(super) fn render_spu_documented(replay: &DocumentedReplay) -> String {
    let mut text = String::new();
    for d in &replay.differences {
        let _ = writeln!(
            text,
            "fuzz spu-documented: {} {} differs mask={:032x} expected={:032x} observed={:032x}",
            d.vector, d.component, d.mask, d.expected, d.observed
        );
    }
    for s in &replay.stopped {
        let _ = writeln!(
            text,
            "fuzz spu-documented: {} stopped at instruction {}: {}",
            s.vector, s.step, s.reason
        );
    }
    let undefined: Vec<String> = replay
        .undefined
        .iter()
        .map(|(question, count)| format!("{}={count}", question.id()))
        .collect();
    let _ = writeln!(
        text,
        "fuzz spu-documented: {} vector(s), {} stopped, {} documented component(s), \
         {} differing; undefined {} [{}]",
        replay.vectors,
        replay.stopped.len(),
        replay.documented,
        replay.differences.len(),
        replay.undefined.values().sum::<usize>(),
        undefined.join(" "),
    );
    text
}
