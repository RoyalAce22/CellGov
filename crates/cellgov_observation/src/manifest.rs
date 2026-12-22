//! TOML manifests declare each microtest's runner inputs, observations, and expected outcome.

use std::collections::BTreeMap;
use std::ops::Range;
use std::path::Path;

use cellgov_micro_suite::SuiteEntry;
use serde::Deserialize;

use crate::observation::ObservedOutcome;

/// A parsed microtest manifest.
#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    /// Test identity.
    pub test: TestSection,
    /// CellGov-side configuration (absent for RPCS3-only tests).
    pub cellgov: Option<CellGovSection>,
    /// RPCS3-side configuration (absent for CellGov-only tests).
    pub rpcs3: Option<Rpcs3Section>,
    /// What to observe and compare.
    pub observe: ObserveSection,
    /// Expected outcome.
    pub expect: ExpectSection,
    /// Console runner settings. If the table is absent, the parser supplies defaults.
    #[serde(default)]
    pub ps3: Ps3Section,
}

impl Manifest {
    /// Console frame filename from `[ps3] result_file`, or `cgov_<name>.bin` by default.
    pub fn result_file_name(&self) -> String {
        result_file_name(&self.test, &self.ps3)
    }
}

/// The tables the console runner reads from a microtest manifest.
///
/// The console parser ignores `[cellgov]` and accepts manifests without a scenario.
#[derive(Debug, Clone, Deserialize)]
pub struct ConsoleManifest {
    /// Test identity.
    pub test: TestSection,
    /// What to observe and compare.
    pub observe: ObserveSection,
    /// Expected outcome.
    pub expect: ExpectSection,
    /// What the console runner needs.
    #[serde(default)]
    pub ps3: Ps3Section,
}

impl ConsoleManifest {
    /// Identity ranges in manifest order. The parser validates their bounds and disjointness.
    pub fn identity_guest_ranges(&self) -> Vec<Range<u64>> {
        self.ps3
            .identity
            .iter()
            .filter_map(|range| guest_range(&self.observe, range))
            .collect()
    }

    /// Console frame filename. See [`Manifest::result_file_name`] for its default.
    pub fn result_file_name(&self) -> String {
        result_file_name(&self.test, &self.ps3)
    }
}

fn result_file_name(test: &TestSection, ps3: &Ps3Section) -> String {
    ps3.result_file
        .clone()
        .unwrap_or_else(|| format!("cgov_{}.bin", test.name))
}

/// The runner joins each name under its own directory, so names must be single path components.
fn is_bare_name(value: &str) -> bool {
    !value.is_empty() && value != "." && value != ".." && !value.contains(['/', '\\'])
}

fn check_ps3(observe: &ObserveSection, ps3: &Ps3Section) -> Result<(), ManifestError> {
    if ps3.timeout_ms == 0 {
        return Err(ManifestError::ZeroTimeout);
    }
    let names = std::iter::once(("appid", ps3.appid.as_str()))
        .chain(ps3.result_file.iter().map(|f| ("result_file", f.as_str())))
        .chain(ps3.files.iter().map(|f| ("files", f.as_str())));
    for (field, value) in names {
        if !is_bare_name(value) {
            return Err(ManifestError::NotABareName {
                field,
                value: value.to_string(),
            });
        }
    }
    if !ps3.portable && ps3.not_portable_reason.is_none() {
        return Err(ManifestError::NotPortableWithoutReason);
    }
    check_ranges(observe, VOLATILE_LIST, &ps3.volatile)?;
    check_ranges(observe, IDENTITY_LIST, &ps3.identity)?;
    check_identity_disjoint(observe, &ps3.identity)
}

/// The `[ps3]` key of the volatile ranges, as a refusal names it.
const VOLATILE_LIST: &str = "volatile";
/// The `[ps3]` key of the identity ranges, as a refusal names it.
const IDENTITY_LIST: &str = "identity";

fn check_ranges(
    observe: &ObserveSection,
    list: &'static str,
    ranges: &[RegionRange],
) -> Result<(), ManifestError> {
    for (index, range) in ranges.iter().enumerate() {
        let Some(region) = observe
            .memory_regions
            .iter()
            .find(|r| r.name == range.region)
        else {
            return Err(ManifestError::RangeRegionUnknown {
                list,
                index,
                region: range.region.clone(),
            });
        };
        if range.size == 0 {
            return Err(ManifestError::RangeEmpty {
                list,
                index,
                region: range.region.clone(),
            });
        }
        match range.offset.checked_add(range.size) {
            Some(end) if end <= region.size => {}
            _ => {
                return Err(ManifestError::RangeOutsideRegion {
                    list,
                    index,
                    region: range.region.clone(),
                    offset: range.offset,
                    size: range.size,
                    region_size: region.size,
                })
            }
        }
    }
    Ok(())
}

/// Comparison classifies byte differences by guest address. The console runner zeros bytes
/// only in the named region, so identity ranges must also be disjoint from other regions.
fn check_identity_disjoint(
    observe: &ObserveSection,
    identity: &[RegionRange],
) -> Result<(), ManifestError> {
    let mut placed: Vec<(usize, Range<u64>)> = Vec::with_capacity(identity.len());
    for (index, range) in identity.iter().enumerate() {
        let guest = guest_range(observe, range)
            .ok_or(ManifestError::IdentityRangeAddressOverflow { index })?;
        if let Some(other) = observe.memory_regions.iter().find(|r| {
            r.name != range.region
                && r.addr < guest.end
                && guest.start < r.addr.saturating_add(r.size)
        }) {
            return Err(ManifestError::IdentityRangeAliased {
                index,
                region: other.name.clone(),
            });
        }
        if let Some((first, _)) = placed
            .iter()
            .find(|(_, other)| other.start < guest.end && guest.start < other.end)
        {
            return Err(ManifestError::IdentityRangesOverlap {
                first: *first,
                second: index,
            });
        }
        placed.push((index, guest));
    }
    Ok(())
}

/// The guest addresses of `range`: its region's `addr` plus its
/// offset. `None` when the region is not declared or the end does not
/// fit in `u64`.
fn guest_range(observe: &ObserveSection, range: &RegionRange) -> Option<Range<u64>> {
    let region = observe
        .memory_regions
        .iter()
        .find(|r| r.name == range.region)?;
    let start = region.addr.checked_add(range.offset)?;
    let end = start.checked_add(range.size)?;
    Some(start..end)
}

/// Top-level test identity.
#[derive(Debug, Clone, Deserialize)]
pub struct TestSection {
    /// Unique test name.
    pub name: String,
}

/// CellGov-side configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct CellGovSection {
    /// Name of a registered `ScenarioFixture` factory.
    pub scenario: String,
    /// Key-value arguments passed to the factory.
    #[serde(default)]
    pub scenario_args: BTreeMap<String, toml::Value>,
    /// Max steps for the CellGov run.
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
}

/// RPCS3-side configuration.
#[derive(Debug, Clone, Deserialize)]
pub struct Rpcs3Section {
    /// Path to the ELF binary, relative to the manifest file.
    pub binary: String,
    /// Decoder mode.
    #[serde(default)]
    pub decoder: DecoderField,
    /// Wall-clock timeout in milliseconds.
    #[serde(default = "default_timeout_ms")]
    pub timeout_ms: u64,
}

/// What to observe and compare between runners.
#[derive(Debug, Clone, Deserialize)]
pub struct ObserveSection {
    /// Memory regions to capture at end of run.
    #[serde(default)]
    pub memory_regions: Vec<MemoryRegionSpec>,
    /// Whether to capture mailbox message sequences.
    #[serde(default)]
    pub mailbox_sequences: bool,
    /// Whether to capture CellGov state hashes.
    #[serde(default)]
    pub final_hashes: bool,
    /// Event classes to include in comparison.
    #[serde(default)]
    pub event_classes: Vec<String>,
}

/// Expected outcome for the test.
#[derive(Debug, Clone, Deserialize)]
pub struct ExpectSection {
    /// Expected test outcome.
    pub outcome: OutcomeField,
}

/// Console runner settings for one microtest. [`parse`] validates the fields.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Ps3Section {
    /// TITLE_ID the packaged EBOOT installs under.
    pub appid: String,
    /// Wall-clock budget for one run on the console, in milliseconds.
    pub timeout_ms: u64,
    /// File name the PPU program writes its CGOV frame to under the
    /// console's result directory. `None` derives it from the test
    /// name; see [`Manifest::result_file_name`].
    pub result_file: Option<String>,
    /// Write the CGOV frame under the program's `USRDIR`. Set this for tests
    /// that lack permission to create files under `/dev_hdd0/tmp`.
    /// The package build uses `CGOV_PS3_RESULT_IN_USRDIR` for the same choice.
    pub result_in_usrdir: bool,
    /// Whether the test should run on a retail console at all.
    pub portable: bool,
    /// Why it is not, when `portable` is false.
    pub not_portable_reason: Option<String>,
    /// Files deployed beside the EBOOT, by name under `build/ps3/`:
    /// the programs the PPU opens under `/app_home/`.
    pub files: Vec<String>,
    /// Bytes that can vary across hardware runs. Comparison zeros them on both sides.
    pub volatile: Vec<RegionRange>,
    /// Bytes derived from console identity. The runner zeros them before writing the capture.
    /// Comparison classifies a differing run as identity only if these ranges cover it in full.
    pub identity: Vec<RegionRange>,
}

impl Default for Ps3Section {
    fn default() -> Self {
        Self {
            appid: default_ps3_appid(),
            timeout_ms: default_ps3_timeout_ms(),
            result_file: None,
            result_in_usrdir: false,
            portable: true,
            not_portable_reason: None,
            files: Vec::new(),
            volatile: Vec::new(),
            identity: Vec::new(),
        }
    }
}

/// A byte range inside an observed region: a volatile range or an
/// identity range of `[ps3]`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegionRange {
    /// Name of the `[observe] memory_regions` entry the range lies in.
    pub region: String,
    /// Offset of the first byte from the region start.
    pub offset: u64,
    /// Number of bytes.
    pub size: u64,
    /// What varies there, for the reader of a comparison report.
    pub reason: String,
}

/// A memory region to observe, as declared in the manifest.
#[derive(Debug, Clone, Deserialize)]
pub struct MemoryRegionSpec {
    /// Region name (used in reports and baseline keys).
    pub name: String,
    /// Address space the region lives in; 0 is the boot process's
    /// space and the default. A spawned child's space is numbered in
    /// spawn order from 1. RPCS3 captures hold space 0 only.
    #[serde(default)]
    pub space: u32,
    /// Guest address of the region start.
    pub addr: u64,
    /// Size in bytes.
    pub size: u64,
    /// Payload byte offset for the console runner. `None` uses [`Self::addr`].
    #[serde(default)]
    pub payload_offset: Option<u64>,
}

impl MemoryRegionSpec {
    /// The region's offset in the CGOV frame payload: `payload_offset`,
    /// or `addr` when the manifest gives none.
    pub fn payload_offset(&self) -> u64 {
        self.payload_offset.unwrap_or(self.addr)
    }
}

/// RPCS3 decoder selection.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DecoderField {
    /// PPU + SPU interpreter.
    #[default]
    Interpreter,
    /// PPU + SPU LLVM recompiler.
    Llvm,
}

/// Expected-outcome field (lowercase string in TOML).
///
/// Variants correspond one-to-one with [`ObservedOutcome`].
///
/// `ProcessExit` accepts `process_exit` and `process-exit` aliases in
/// addition to the canonical lowercase `processexit`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, strum::VariantArray)]
#[serde(rename_all = "lowercase")]
pub enum OutcomeField {
    /// Test ran to completion.
    Completed,
    /// Test stalled (deadlock or livelock).
    Stalled,
    /// Test exceeded its time or step budget.
    Timeout,
    /// Test faulted.
    Fault,
    /// Title exited via `sys_process_exit`.
    #[serde(alias = "process_exit", alias = "process-exit")]
    ProcessExit,
}

impl From<OutcomeField> for ObservedOutcome {
    fn from(o: OutcomeField) -> Self {
        match o {
            OutcomeField::Completed => ObservedOutcome::Completed,
            OutcomeField::Stalled => ObservedOutcome::Stalled,
            OutcomeField::Timeout => ObservedOutcome::Timeout,
            OutcomeField::Fault => ObservedOutcome::Fault,
            OutcomeField::ProcessExit => ObservedOutcome::ProcessExit,
        }
    }
}

fn default_max_steps() -> usize {
    10000
}

fn default_timeout_ms() -> u64 {
    5000
}

fn default_ps3_appid() -> String {
    "CGOV00001".to_string()
}

fn default_ps3_timeout_ms() -> u64 {
    30_000
}

/// Why manifest loading failed.
#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    /// File system error.
    #[error("manifest I/O: {0}")]
    Io(#[from] std::io::Error),
    /// TOML parse error.
    #[error("manifest parse: {0}")]
    Parse(#[from] toml::de::Error),
    /// A zero `[ps3] timeout_ms`.
    #[error("manifest [ps3]: timeout_ms must be greater than zero")]
    ZeroTimeout,
    /// A `[ps3]` value that must be one file or directory name is empty,
    /// `.`, `..`, or carries a path separator.
    #[error("manifest [ps3]: {field} value {value:?} is not a bare file name")]
    NotABareName {
        /// The field: `appid`, `result_file` or `files`.
        field: &'static str,
        /// The value as written.
        value: String,
    },
    /// `[ps3] portable = false` with no `not_portable_reason`.
    #[error("manifest [ps3]: portable = false needs a not_portable_reason")]
    NotPortableWithoutReason,
    /// A volatile or identity range names a region `[observe]` does not
    /// declare.
    #[error(
        "manifest [ps3]: {list} range {index} names region {region:?}, which [observe] does not declare"
    )]
    RangeRegionUnknown {
        /// The `[ps3]` key that holds the range: `volatile` or `identity`.
        list: &'static str,
        /// Position of the range in its list.
        index: usize,
        /// The region name the range gave.
        region: String,
    },
    /// A volatile or identity range covers no bytes.
    #[error("manifest [ps3]: {list} range {index} in region {region:?} is empty")]
    RangeEmpty {
        /// The `[ps3]` key that holds the range: `volatile` or `identity`.
        list: &'static str,
        /// Position of the range in its list.
        index: usize,
        /// The region the range names.
        region: String,
    },
    /// A volatile or identity range runs past the end of its region.
    #[error(
        "manifest [ps3]: {list} range {index} at offset {offset} of {size} bytes runs past region {region:?} of {region_size} bytes"
    )]
    RangeOutsideRegion {
        /// The `[ps3]` key that holds the range: `volatile` or `identity`.
        list: &'static str,
        /// Position of the range in its list.
        index: usize,
        /// The region the range names.
        region: String,
        /// The range's first byte, from the region start.
        offset: u64,
        /// The range's byte count.
        size: u64,
        /// The region's byte count.
        region_size: u64,
    },
    /// An identity range's end guest address, one past its last byte,
    /// does not fit in `u64`.
    #[error("manifest [ps3]: identity range {index} has an end address past u64::MAX")]
    IdentityRangeAddressOverflow {
        /// Position of the range in `[ps3] identity`.
        index: usize,
    },
    /// An identity range's guest bytes lie in another observed region,
    /// in any space.
    #[error(
        "manifest [ps3]: identity range {index} shares guest addresses with region {region:?}"
    )]
    IdentityRangeAliased {
        /// Position of the range in `[ps3] identity`.
        index: usize,
        /// The other region that holds some of the range's addresses.
        region: String,
    },
    /// Two identity ranges share a guest address.
    #[error("manifest [ps3]: identity ranges {first} and {second} overlap")]
    IdentityRangesOverlap {
        /// Position of the earlier range in `[ps3] identity`.
        first: usize,
        /// Position of the later range in `[ps3] identity`.
        second: usize,
    },
}

/// Load and parse a manifest from a TOML file.
pub fn load(path: &Path) -> Result<Manifest, ManifestError> {
    let text = std::fs::read_to_string(path)?;
    parse(&text)
}

/// Parse a manifest from a TOML string.
pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
    let manifest: Manifest = toml::from_str(text)?;
    check_ps3(&manifest.observe, &manifest.ps3)?;
    Ok(manifest)
}

/// Load the console runner's view of a manifest from a TOML file.
pub fn load_console(path: &Path) -> Result<ConsoleManifest, ManifestError> {
    let text = std::fs::read_to_string(path)?;
    parse_console(&text)
}

/// Parse the console runner's view of a manifest from a TOML string.
pub fn parse_console(text: &str) -> Result<ConsoleManifest, ManifestError> {
    let manifest: ConsoleManifest = toml::from_str(text)?;
    check_ps3(&manifest.observe, &manifest.ps3)?;
    Ok(manifest)
}

/// Load a suite entry's console manifest.
/// A family case uses the family manifest, with the case ID as the test name.
pub fn load_console_entry(entry: &SuiteEntry) -> Result<ConsoleManifest, ManifestError> {
    let mut manifest = load_console(&entry.manifest_path())?;
    if entry.row.is_some() {
        manifest.test.name.clone_from(&entry.id);
    }
    Ok(manifest)
}

#[cfg(test)]
#[path = "tests/manifest_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/family_entry_tests.rs"]
mod family_entry_tests;

#[cfg(test)]
#[path = "tests/ps3_section_tests.rs"]
mod ps3_section_tests;
