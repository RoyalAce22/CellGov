//! Defines the `cellgov` command tree and the arguments that handlers receive.

mod boot;
mod dev;
mod diff;
mod entry;
mod fuzz;
mod globals;
mod log;
mod ps3;
pub(crate) mod ref_db;
pub(crate) mod ref_facts;
mod store;
mod tree;
mod value;

pub(crate) use boot::{
    override_flags, BenchArgs, BenchGateArgs, BootLogArgs, BootRunArgs, BootSelection,
    GuestOutputArgs, TitleSelector,
};
#[cfg(feature = "decrypt")]
pub(crate) use dev::{CallerCensusArgs, Lv2ExtractArgs};
pub(crate) use dev::{
    CliGenArgs, CompletionShell, CompletionsArgs, DevCommand, DisasmArgs, FixtureGenArgs,
    FuncsArgs, GenManifestArgs, PpuCensusArgs, PpuCoverageGenArgs, PpuTraceReplayArgs,
    PrxImportsArgs, RecordAnchorsArgs, RelationsCheckArgs, RelationsGenArgs, Rpcs3AttributeArgs,
    SpuCensusArgs, SpuDisasmArgs, TitleCensusScope, TitlesGenArgs, WorkspaceGenArgs,
    MAX_DISASM_COUNT,
};
pub(crate) use dev::{HypercallCensusArgs, Lv2CensusArgs, Lv2DiscoverArgs, RepositoryCensusArgs};
pub(crate) use diff::{
    CompareArgs, DiffCommand, ExploreArgs, ExploreCommand, ExploreTitleArgs, OutputFormat,
    ScenarioCommand,
};
pub(crate) use entry::{die_usage, parse_or_exit};
#[cfg(test)]
pub(crate) use entry::{parse_with_path, try_parse};
pub(crate) use fuzz::{
    FuzzArgs, FuzzCampaignArgs, FuzzCensusArgs, FuzzCensusMergeArgs, FuzzCheck, FuzzCommand,
    FuzzCompareArgs, FuzzEvaluateArgs, FuzzPpuReferenceArgs, FuzzPromoteArgs, FuzzRawArgs,
    FuzzRawDecoder, FuzzReduction, FuzzRegressionProfile, FuzzReplayArgs, FuzzSemanticArgs,
    FuzzSemanticTarget, FuzzSmokeArgs, FuzzSpuDocumentedArgs, FuzzSpuReferenceArgs, WordScopeArgs,
};
#[cfg(test)]
pub(crate) use fuzz::{FuzzEvaluateEngine, FuzzReductionPolicy, FuzzStrategy};
#[cfg(test)]
pub(crate) use fuzz::{
    CAMPAIGN_EXIT_CODES, COMPARE_EXIT_CODES, EVALUATE_EXIT_CODES, PROMOTE_EXIT_CODES,
    RAW_EXIT_CODES, REPLAY_EXIT_CODES, SEMANTIC_EXIT_CODES, SMOKE_EXIT_CODES,
};
#[cfg(test)]
pub(crate) use globals::{global_refusal, GlobalRefusal};
pub(crate) use log::{LogCommand, LogShareArgs};
#[cfg(test)]
pub(crate) use ps3::PS3_EXIT_CODES;
pub(crate) use ps3::{Ps3Command, Ps3Debugger, Ps3Identity, Ps3ManifestArgs};
pub(crate) use store::{
    FirmwareCommand, FirmwareInstallArgs, FirmwareUninstallArgs, InstallContainerArgs, KeysCommand,
    KeysPathArgs, SelfCommand, SelfDecryptArgs, TitleCommand, TitleInstallArgs, UninstallArgs,
    VfsOutput,
};
pub(crate) use tree::{BootCommand, Cli, Command, Globals};

#[cfg(test)]
#[path = "tests/parse_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/boot_override_parse_tests.rs"]
mod boot_override_parse_tests;

#[cfg(test)]
#[path = "tests/explore_globals_tests.rs"]
mod explore_globals_tests;
