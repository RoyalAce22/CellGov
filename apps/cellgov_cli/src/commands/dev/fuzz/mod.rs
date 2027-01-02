//! `cellgov dev fuzz`: the interpreter campaigns and the decoder sweeps.
//!
//! Every verb hands its typed arguments to one engine call. Every result
//! reaches the terminal and the exit status through the typed records in
//! [`outcome`].

mod artifact;
mod campaign;
mod census;
mod census_merge;
mod census_report;
mod compare;
mod error;
mod evaluate;
mod evaluation_file;
mod host;
mod options;
mod outcome;
mod ppu_instruction;
mod ppu_reference;
mod ppu_sequence;
mod promote;
mod raw;
mod replay;
mod semantic;
mod smoke;
mod spu_documented;
mod spu_instruction;
mod spu_reference;
mod spu_sequence;
mod word_scope;

use clap::{Args, Subcommand};

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

pub(crate) use error::FuzzCliError;

/// Fuzz command family.
#[derive(Debug, Args)]
pub(crate) struct FuzzArgs {
    #[command(subcommand)]
    pub command: FuzzCommand,
}

impl ReadsGlobals for FuzzArgs {
    fn globals_read(&self) -> GlobalsRead {
        self.command.globals_read()
    }
}

/// Interpreter campaign or decoder sweep selected by the operator.
#[derive(Debug, Subcommand)]
pub(crate) enum FuzzCommand {
    /// Check generated PPU instructions.
    PpuInstruction(ppu_instruction::FuzzPpuInstructionArgs),
    /// Check generated PPU sequences.
    PpuSequence(ppu_sequence::FuzzPpuSequenceArgs),
    /// Check generated SPU instructions.
    SpuInstruction(spu_instruction::FuzzSpuInstructionArgs),
    /// Check generated SPU sequences.
    SpuSequence(spu_sequence::FuzzSpuSequenceArgs),
    /// Enumerate interpreter-owned semantic classes.
    Semantic(semantic::FuzzSemanticArgs),
    /// Scan raw instruction words through one decoder.
    Raw(raw::FuzzRawArgs),
    /// Classify every PPU word in a range against the decoder, the encoder and the gap tables.
    Census(census::FuzzCensusArgs),
    /// Merge census shards that tile one word interval into one result.
    CensusMerge(census_merge::FuzzCensusMergeArgs),
    /// Replay a versioned finding artifact against its original engine.
    Replay(replay::FuzzReplayArgs),
    /// Run repeated trials of one engine at one budget and store their distributions.
    Evaluate(evaluate::FuzzEvaluateArgs),
    /// Rank a stored evaluation against a baseline at equal budgets.
    Compare(compare::FuzzCompareArgs),
    /// Run the bounded smoke set and hold every finding to a promoted regression.
    Smoke(smoke::FuzzSmokeArgs),
    /// Promote a minimized finding artifact into a regression directory as open.
    Promote(promote::FuzzPromoteArgs),
    /// Replay every SPU reference file in a directory and name each SPU unit with no file.
    SpuReference(spu_reference::FuzzSpuReferenceArgs),
    /// Replay every PPU reference file in a directory and name each PPU unit with no file.
    PpuReference(ppu_reference::FuzzPpuReferenceArgs),
    /// Generate the SPU floating-point vectors the documents define and replay them.
    SpuDocumented(spu_documented::FuzzSpuDocumentedArgs),
}

impl ReadsGlobals for FuzzCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::PpuInstruction(args) => args.globals_read(),
            Self::PpuSequence(args) => args.globals_read(),
            Self::SpuInstruction(args) => args.globals_read(),
            Self::SpuSequence(args) => args.globals_read(),
            Self::Semantic(args) => args.globals_read(),
            Self::Raw(args) => args.globals_read(),
            Self::Census(args) => args.globals_read(),
            Self::CensusMerge(args) => args.globals_read(),
            Self::Replay(args) => args.globals_read(),
            Self::Evaluate(args) => args.globals_read(),
            Self::Compare(args) => args.globals_read(),
            Self::Smoke(args) => args.globals_read(),
            Self::Promote(args) => args.globals_read(),
            Self::SpuReference(args) => args.globals_read(),
            Self::PpuReference(args) => args.globals_read(),
            Self::SpuDocumented(args) => args.globals_read(),
        }
    }
}

pub(crate) const EXAMPLES: &[Examples] = &[
    ppu_instruction::EXAMPLES,
    ppu_sequence::EXAMPLES,
    spu_instruction::EXAMPLES,
    spu_sequence::EXAMPLES,
    semantic::EXAMPLES,
    raw::EXAMPLES,
    census::EXAMPLES,
    census_merge::EXAMPLES,
    replay::EXAMPLES,
    evaluate::EXAMPLES,
    compare::EXAMPLES,
    smoke::EXAMPLES,
    promote::EXAMPLES,
    spu_reference::EXAMPLES,
    ppu_reference::EXAMPLES,
    spu_documented::EXAMPLES,
];

pub(super) fn run(args: &FuzzArgs, globals: &Globals) -> Result<CommandExitCode, CommandError> {
    run_verb(&args.command, globals).map_err(CommandError::from)
}

fn run_verb(command: &FuzzCommand, globals: &Globals) -> Result<CommandExitCode, FuzzCliError> {
    match command {
        FuzzCommand::PpuInstruction(args) => ppu_instruction::run(args, globals),
        FuzzCommand::PpuSequence(args) => ppu_sequence::run(args, globals),
        FuzzCommand::SpuInstruction(args) => spu_instruction::run(args, globals),
        FuzzCommand::SpuSequence(args) => spu_sequence::run(args, globals),
        FuzzCommand::Semantic(args) => semantic::run(args, globals),
        FuzzCommand::Raw(args) => raw::run(args, globals),
        FuzzCommand::Census(args) => census::run(args, globals),
        FuzzCommand::CensusMerge(args) => census_merge::run(args, globals),
        FuzzCommand::Replay(args) => replay::run(args, globals),
        FuzzCommand::Evaluate(args) => evaluate::run(args, globals),
        FuzzCommand::Compare(args) => compare::run(args, globals),
        FuzzCommand::Smoke(args) => smoke::run(args, globals),
        FuzzCommand::Promote(args) => promote::run(args, globals),
        FuzzCommand::SpuReference(args) => spu_reference::run(args, globals),
        FuzzCommand::PpuReference(args) => ppu_reference::run(args, globals),
        FuzzCommand::SpuDocumented(args) => spu_documented::run(args, globals),
    }
}

#[cfg(test)]
#[path = "tests/harness.rs"]
mod harness;

#[cfg(test)]
#[path = "tests/fuzz_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/outcome_tests.rs"]
mod outcome_tests;

#[cfg(test)]
#[path = "tests/component_clause_tests.rs"]
mod component_clause_tests;

#[cfg(test)]
#[path = "tests/guard_tests.rs"]
mod guard_tests;

#[cfg(test)]
#[path = "tests/evaluate_tests.rs"]
mod evaluate_tests;

#[cfg(test)]
#[path = "tests/smoke_tests.rs"]
mod smoke_tests;

#[cfg(test)]
#[path = "tests/census_tests.rs"]
mod census_tests;

#[cfg(test)]
#[path = "tests/spu_reference_tests.rs"]
mod spu_reference_tests;

#[cfg(test)]
#[path = "tests/spu_documented_tests.rs"]
mod spu_documented_tests;

#[cfg(test)]
#[path = "tests/reached_tests.rs"]
mod reached_tests;

#[cfg(test)]
#[path = "tests/ppu_reference_tests.rs"]
mod ppu_reference_tests;
