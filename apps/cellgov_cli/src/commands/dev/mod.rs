//! `cellgov dev ...` -- maintainer tooling.

#[cfg(feature = "decrypt")]
mod caller_census;
mod cli_gen;
pub(crate) mod completions;
mod disasm;
pub(crate) mod disasm_count;
mod fixture_gen;
mod funcs;
pub(crate) mod fuzz;
mod gen_manifest;
mod hypercall_census;
mod lv2_census;
mod lv2_discover;
#[cfg(feature = "decrypt")]
mod lv2_extract;
pub(crate) mod oracle_gap;
mod ppu_census;
mod ppu_coverage_gen;
mod ppu_trace_replay;
mod prx_imports;
mod record_anchors;
pub(crate) mod reference;
mod relations_check;
mod relations_gen;
pub(crate) mod repository_census;
mod rpcs3_attribute;
mod spu_census;
mod spu_disasm;
pub(crate) mod table_files;
pub(crate) mod title_census_scope;
mod titles_gen;
mod workspace_gen;

use crate::cli::exit::{CommandError, CommandExitCode};
use crate::cli::parse::{Globals, GlobalsRead, ReadsGlobals};
use crate::cli::reference::Examples;

/// `cellgov dev ...`
#[derive(Debug, clap::Subcommand)]
pub(crate) enum DevCommand {
    /// Query the archives under docs/reference from the workspace root.
    #[command(subcommand)]
    Ref(reference::RefCommand),
    /// Disassemble a guest ELF at a virtual address.
    Disasm(disasm::DisasmArgs),
    /// Disassemble an SPU image: an SPU ELF, one embedded in another
    /// file, or a raw local-store image.
    SpuDisasm(spu_disasm::SpuDisasmArgs),
    /// Count the SPU instruction words of installed titles by mnemonic
    /// and decoder class.
    SpuCensus(spu_census::SpuCensusArgs),
    /// Count the PPU instruction words of installed titles by
    /// architectural unit and by what CellGov does with each.
    PpuCensus(ppu_census::PpuCensusArgs),
    /// Regenerate `docs/reference/ppu/coverage.md` from the tracked PPU evidence.
    PpuCoverageGen(ppu_coverage_gen::PpuCoverageGenArgs),
    /// Print a PRX or executable's import table.
    PrxImports(prx_imports::PrxImportsArgs),
    /// Print the OPD-derived function map for an ELF or PRX.
    Funcs(funcs::FuncsArgs),
    /// Locate the syscall dispatch table in a decrypted LV2 kernel.
    Lv2Discover(lv2_discover::Lv2DiscoverArgs),
    /// Emit the LV2 census rows for one firmware version.
    Lv2Census(lv2_census::Lv2CensusArgs),
    /// Emit the LV1 hypercall site rows of one LV2 kernel.
    HypercallCensus(hypercall_census::HypercallCensusArgs),
    /// Boot one LV2 kernel from its entry and emit its repository reads.
    RepositoryCensus(repository_census::RepositoryCensusArgs),
    /// Decrypt one installed firmware's stored LV2 kernel.
    #[cfg(feature = "decrypt")]
    Lv2Extract(lv2_extract::Lv2ExtractArgs),
    /// Extract the PPU syscall caller census from installed firmware.
    #[cfg(feature = "decrypt")]
    CallerCensus(caller_census::CallerCensusArgs),
    /// Answer which HLE call wrote a guest address, from a trace.
    Rpcs3Attribute(rpcs3_attribute::Rpcs3AttributeArgs),
    /// Regenerate a title's cross-runner fixture directory.
    FixtureGen(Box<fixture_gen::FixtureGenArgs>),
    /// Regenerate the title documents from the registry and fixtures.
    TitlesGen(titles_gen::TitlesGenArgs),
    /// Regenerate the `docs/cli/` pages from this command tree.
    CliGen(cli_gen::CliGenArgs),
    /// Regenerate Cargo-derived regions of `docs/architecture/workspace.md`.
    WorkspaceGen(workspace_gen::WorkspaceGenArgs),
    /// Regenerate the SPU sequence-relation catalog from its rows.
    RelationsGen(relations_gen::RelationsGenArgs),
    /// Check a fused form's result states against the relation catalog.
    RelationsCheck(relations_check::RelationsCheckArgs),
    /// Print a shell completion script for this command tree.
    Completions(completions::CompletionsArgs),
    /// Emit a title-manifest stub from an install record.
    GenManifest(gen_manifest::GenManifestArgs),
    /// Re-measure titles and rewrite their committed anchors.
    RecordAnchors(record_anchors::RecordAnchorsArgs),
    /// Build the local oracle-gap overlay from the operator checkout.
    OracleGap(oracle_gap::OracleGapArgs),
    /// Replay an RPCS3 PPU instruction trace and report each decoded kind.
    PpuTraceReplay(ppu_trace_replay::PpuTraceReplayArgs),
    /// Run a typed interpreter or decoder campaign.
    Fuzz(fuzz::FuzzArgs),
}

impl ReadsGlobals for DevCommand {
    fn globals_read(&self) -> GlobalsRead {
        match self {
            Self::Ref(args) => args.globals_read(),
            Self::Disasm(args) => args.globals_read(),
            Self::SpuDisasm(args) => args.globals_read(),
            Self::SpuCensus(args) => args.globals_read(),
            Self::PpuCensus(args) => args.globals_read(),
            Self::PpuCoverageGen(args) => args.globals_read(),
            Self::PrxImports(args) => args.globals_read(),
            Self::Funcs(args) => args.globals_read(),
            Self::Lv2Discover(args) => args.globals_read(),
            Self::Lv2Census(args) => args.globals_read(),
            Self::HypercallCensus(args) => args.globals_read(),
            Self::RepositoryCensus(args) => args.globals_read(),
            #[cfg(feature = "decrypt")]
            Self::Lv2Extract(args) => args.globals_read(),
            #[cfg(feature = "decrypt")]
            Self::CallerCensus(args) => args.globals_read(),
            Self::Rpcs3Attribute(args) => args.globals_read(),
            Self::FixtureGen(args) => args.globals_read(),
            Self::TitlesGen(args) => args.globals_read(),
            Self::CliGen(args) => args.globals_read(),
            Self::WorkspaceGen(args) => args.globals_read(),
            Self::RelationsGen(args) => args.globals_read(),
            Self::RelationsCheck(args) => args.globals_read(),
            Self::Completions(args) => args.globals_read(),
            Self::GenManifest(args) => args.globals_read(),
            Self::RecordAnchors(args) => args.globals_read(),
            Self::OracleGap(args) => args.globals_read(),
            Self::PpuTraceReplay(args) => args.globals_read(),
            Self::Fuzz(args) => args.globals_read(),
        }
    }
}

pub(crate) const EXAMPLES: &[Examples] = &[
    disasm::EXAMPLES,
    spu_disasm::EXAMPLES,
    spu_census::EXAMPLES,
    ppu_census::EXAMPLES,
    ppu_coverage_gen::EXAMPLES,
    prx_imports::EXAMPLES,
    funcs::EXAMPLES,
    lv2_discover::EXAMPLES,
    lv2_census::EXAMPLES,
    hypercall_census::EXAMPLES,
    repository_census::EXAMPLES,
    #[cfg(feature = "decrypt")]
    lv2_extract::EXAMPLES,
    #[cfg(feature = "decrypt")]
    caller_census::EXAMPLES,
    rpcs3_attribute::EXAMPLES,
    fixture_gen::EXAMPLES,
    titles_gen::EXAMPLES,
    cli_gen::EXAMPLES,
    workspace_gen::EXAMPLES,
    relations_gen::EXAMPLES,
    relations_check::EXAMPLES,
    completions::EXAMPLES,
    gen_manifest::EXAMPLES,
    record_anchors::EXAMPLES,
    oracle_gap::EXAMPLES,
    ppu_trace_replay::EXAMPLES,
];

pub(crate) fn run(
    command: &DevCommand,
    globals: &Globals,
) -> Result<CommandExitCode, CommandError> {
    match command {
        DevCommand::Ref(args) => reference::run(args, globals),
        DevCommand::Disasm(args) => disasm::run(args, globals),
        DevCommand::SpuDisasm(args) => spu_disasm::run(args, globals),
        DevCommand::SpuCensus(args) => spu_census::run(args, globals),
        DevCommand::PpuCensus(args) => ppu_census::run(args, globals),
        DevCommand::PpuCoverageGen(args) => ppu_coverage_gen::run(args, globals),
        DevCommand::PrxImports(args) => prx_imports::run(args, globals),
        DevCommand::Funcs(args) => funcs::run(args, globals),
        DevCommand::Lv2Discover(args) => lv2_discover::run(args, globals),
        DevCommand::Lv2Census(args) => lv2_census::run(args, globals),
        DevCommand::HypercallCensus(args) => hypercall_census::run(args, globals),
        DevCommand::RepositoryCensus(args) => repository_census::run(args, globals),
        #[cfg(feature = "decrypt")]
        DevCommand::Lv2Extract(args) => lv2_extract::run(args, globals),
        #[cfg(feature = "decrypt")]
        DevCommand::CallerCensus(args) => caller_census::run(args, globals),
        DevCommand::Rpcs3Attribute(args) => rpcs3_attribute::run(args, globals),
        DevCommand::FixtureGen(args) => fixture_gen::run(args, globals),
        DevCommand::TitlesGen(args) => titles_gen::run(args, globals),
        DevCommand::CliGen(args) => cli_gen::run(args, globals),
        DevCommand::WorkspaceGen(args) => workspace_gen::run(args, globals),
        DevCommand::RelationsGen(args) => relations_gen::run(args, globals),
        DevCommand::RelationsCheck(args) => relations_check::run(args, globals),
        DevCommand::Completions(args) => completions::run(args, globals),
        DevCommand::GenManifest(args) => gen_manifest::run(args, globals),
        DevCommand::RecordAnchors(args) => record_anchors::run(args, globals),
        DevCommand::OracleGap(args) => oracle_gap::run(args, globals),
        DevCommand::PpuTraceReplay(args) => ppu_trace_replay::run(args, globals),
        DevCommand::Fuzz(args) => fuzz::run(args, globals),
    }
}

#[cfg(test)]
#[path = "tests/census_support.rs"]
mod census_support;
