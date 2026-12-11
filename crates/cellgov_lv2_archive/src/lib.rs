//! The LV2 archive: the text tables under `docs/reference/lv2/`, the rules they
//! obey, and the text form of the operator-local oracle-gap overlay.
//!
//! Text in, text out: nothing here opens a file. The `lv2_archive`
//! integration test does the I/O for the generated files: it fails when
//! they drift, and writes them under `CELLGOV_REGENERATE=1`.
//!
//! The runtime never calls this crate. It reads the kernel model's
//! request classification and fidelity map from `cellgov_lv2`, and
//! nothing in `cellgov_lv2` depends on it.
//!
//! The lv1 hypercall and repository censuses are in `cellgov_lv1_archive`.
//! That crate uses this crate's table machinery and firmware tables, and
//! this crate never depends on it.
//!
//! Of the PUP material, this crate holds only the `pup.tsv` rows. The
//! PUP container layout stays in `cellgov_ps3_abi::format::pup`.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

mod behavior;
mod caller;
mod census;
mod coverage;
mod extraction;
mod firmware;
mod handling;
mod name;
mod oracle_gap;
mod pup;
mod spec;
mod sql;
mod table;
mod transitions;
mod unmodelled;

#[cfg(test)]
#[path = "tests/reader_refusal_tests.rs"]
mod reader_refusal_tests;

pub use behavior::{
    arm_token, foldable, parse_citation, parse_witness, provenance_ref_fits, Witness, DOC_KEYS,
    WITNESS_CRATES,
};
pub use caller::{
    caller_rows, caller_tsv, caller_unresolved_rows, caller_unresolved_tsv, reach_rows, reach_tsv,
    CallerCensus, CallerRow, CallerUnresolvedRow, ReachRow,
};
pub use census::{
    census_file, census_rows, census_tsv, gate_rows, gate_tsv, kernel_rows, kernel_tsv,
    presence_rows, presence_tsv, stub_rows, stub_tsv, subentry_rows, subentry_tsv, CensusClass,
    CensusRow, DispatchShape, GateRow, GateState, KernelRow, PresenceError, PresenceRow, StubRow,
    SubentryRow,
};
pub use coverage::{coverage_rows, coverage_tsv, CoverageRow, CoverageScope};
pub use extraction::{
    census_needs_write, check_kernel_elf, control_flags1_read, gate_digest, merge_extraction,
    select_pup, selector_slot_name, subentry_digest, validate_existing, ExtractedRows,
    ExtractionError, KernelElfError, PupExtraction,
};
pub use firmware::{
    check_firmware_rows, firmware_rows, is_version_key, FirmwareRole, FirmwareRow,
    FirmwareTableError,
};
pub use handling::{
    arm_rows, arm_tsv, route_rows, route_tsv, ArmRow, HandlingCounts, Route, RouteRow,
};
pub use name::{
    conflict_rows, conflicts_tsv, macro_name_rows, name_rows, name_tsv, uncorroborated,
    with_cellgov_rows, ConflictRow, Disagreement, NameRow, NameSource, CELLGOV_CONSTANT_PATH,
};
pub use oracle_gap::{
    overlay_text, parse_overlay, unbound_ordinals, OverlayParseError, OVERLAY_ORDINAL_HEADER,
    OVERLAY_REVISION_KEY,
};
pub use pup::{check_pup_rows, checked_pup_rows, pup_rows, PupRow, PupTableError, PupTsvError};
pub use spec::{
    files, manifest, Column, ColumnKind, ManifestRow, OwnerClass, TableSpec, View, ARM, BEHAVIOR,
    BEHAVIOR_GATE, CALLER, CALLER_GATE, CALLER_REGENERATE, CALLER_UNRESOLVED, CAPABILITY_GATE,
    CENSUS, CENSUS_CLASSES, CENSUS_GATE, CENSUS_REGENERATE, COMPARISON_STATES, CONFLICTS, COVERAGE,
    COVERAGE_SCOPES, DISAGREEMENTS, DISCOVERY_CONFIDENCE, DISCOVERY_METHODS, DISPATCH_SHAPES,
    ENTRY_FORMATS, EXCEPTIONS, FIDELITY_LABELS, FIRMWARE, FIRMWARE_GATE, FIRMWARE_ROLES, GATE,
    GATE_STATES, KERNEL, NAME, NAME_GATE, NAME_REGENERATE, NAME_SOURCES, ORDINAL_ROUTE_FK,
    PRESENCE, PRIMARY_LABELS, PRIORITY, PROVENANCE_KINDS, PUP, PUP_GATE, PUP_SHA256_FK, REACH,
    REGENERATE, ROUTE, ROUTE_LABELS, SCHEMA_VERSION, SELECTOR_SLOTS, STUB, SUBENTRY,
    SUBENTRY_ATTRIBUTION, SUBENTRY_SOURCES, TABLES, TRANSITIONS, TRANSITION_KINDS, VIEWS,
};
pub use sql::{build_sql, create_table_sql, import_sql, schema_sql, sql_banner, SQLITE_VERSION};
pub use table::{
    check_references, checked_rows, parse, render, ArchiveError, CheckedRow, Table, NONE,
};
pub use transitions::{
    transitions, transitions_tsv, ComparisonState, TransitionKind, TransitionRow,
};
pub use unmodelled::{
    census_class_label, takes_caller_evidence, unmodelled_syscalls, UnmodelledSyscall,
};
