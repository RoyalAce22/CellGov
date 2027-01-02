//! `cellgov dev fuzz semantic`: descriptor-derived semantic enumeration.

use clap::{Args, ValueEnum};

use cellgov_fuzz::semantic_sweep::{sweep_ppu, sweep_spu, SemanticSweepReport};

use super::error::FuzzCliError;
use super::host::{reports_progress, write_stdout};
use super::outcome::{render_semantic_summary, SemanticSummary};
use crate::cli::exit::CommandExitCode;
use crate::cli::exit_codes;
use crate::cli::parse::{Globals, GlobalsRead, Reads, ReadsGlobals};
use crate::cli::reference::Examples;

/// The outcomes `dev fuzz semantic` has beyond the shared 0-5 contract.
pub(super) const SEMANTIC_EXIT_CODES: &str = "Exit codes particular to this command:
  1   a descriptor registry disagreed with its interpreter
  141 stdout was closed by a downstream reader";

pub(super) const EXAMPLES: Examples = Examples {
    path: "dev fuzz semantic",
    lines: &["cellgov dev fuzz semantic both"],
};

/// Settings for a descriptor-derived semantic enumeration.
#[derive(Debug, Args)]
#[command(after_help = SEMANTIC_EXIT_CODES)]
pub(crate) struct FuzzSemanticArgs {
    /// Interpreter registry to enumerate.
    #[arg(value_enum, default_value_t = FuzzSemanticTarget::Both)]
    pub target: FuzzSemanticTarget,
    /// Report a line after each selected interpreter.
    #[arg(long)]
    pub progress: bool,
}

/// Interpreter set for descriptor-derived enumeration.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum FuzzSemanticTarget {
    /// Enumerate both interpreter registries.
    Both,
    /// Enumerate only PPU descriptors.
    Ppu,
    /// Enumerate only SPU descriptors.
    Spu,
}

impl ReadsGlobals for FuzzSemanticArgs {
    fn globals_read(&self) -> GlobalsRead {
        GlobalsRead {
            vfs_root: Reads::No,
            format: Reads::No,
            quiet: Reads::only_with(self.progress, "--progress"),
            verbose: Reads::No,
            force_ansi: Reads::No,
        }
    }
}

pub(super) fn run(
    args: &FuzzSemanticArgs,
    globals: &Globals,
) -> Result<CommandExitCode, FuzzCliError> {
    let mut reports = Vec::<(&'static str, SemanticSweepReport)>::new();
    if matches!(
        args.target,
        FuzzSemanticTarget::Both | FuzzSemanticTarget::Ppu
    ) {
        reports.push((
            "ppu",
            sweep_ppu(&cellgov_ppu::instruction::fuzz::generation_descriptors()),
        ));
        if reports_progress(args.progress, globals.quiet) {
            eprintln!("fuzz: enumerated PPU descriptors");
        }
    }
    if matches!(
        args.target,
        FuzzSemanticTarget::Both | FuzzSemanticTarget::Spu
    ) {
        reports.push((
            "spu",
            sweep_spu(&cellgov_spu::fuzz::generation_descriptors()),
        ));
        if reports_progress(args.progress, globals.quiet) {
            eprintln!("fuzz: enumerated SPU descriptors");
        }
    }
    let mut failed = false;
    for (name, report) in reports {
        failed |= !report.is_clean();
        write_stdout(&render_semantic_summary(&SemanticSummary {
            interpreter: name,
            kinds: report.expected_kinds.len(),
            witnesses: report.witnesses.len(),
            findings: report.findings.len(),
            refusals: report.expected_refusals,
        }))?;
    }
    Ok(if failed {
        CommandExitCode::new(exit_codes::FAILED)
    } else {
        CommandExitCode::SUCCESS
    })
}
