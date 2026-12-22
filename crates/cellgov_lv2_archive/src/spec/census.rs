//! The extracted kernel census tables and the generated reductions over them.

use super::handling::SELECTOR_SLOTS;
use super::schema::{GATE, ORDINAL_ROUTE_FK, REGENERATE};
use cellgov_archive::{Column, ColumnKind, OwnerClass, TableSpec, PUP_SHA256_FK};

/// Provides the command that refreshes extracted rows for one kernel.
pub const CENSUS_REGENERATE: &str =
    "cargo run --release -p cellgov_cli -- dev lv2-census <ELF> --fw <VERSION> --pup-sha256 <SHA256> --output-dir docs/reference/lv2";

/// Names the self-contained gate for extracted kernel census rows.
pub const CENSUS_GATE: &str = "kernel_census_rows_are_well_formed";

/// Lists the accepted labels for `kernel.entry_format`.
pub const ENTRY_FORMATS: &[&str] = &["ppc64_descriptor_pointer"];

/// Lists the accepted labels for `kernel.discovery_method`.
pub const DISCOVERY_METHODS: &[&str] = &["sc_vector_descriptor_array"];

/// Lists the accepted labels for `kernel.confidence`.
pub const DISCOVERY_CONFIDENCE: &[&str] = &["high"];

/// Lists the accepted labels for extracted dispatch classes.
pub const CENSUS_CLASSES: &[&str] = &["implemented", "stub", "absent"];

/// Lists the accepted labels for `census.dispatch`.
pub const DISPATCH_SHAPES: &[&str] = &["flat", "subtable", "chain_incomplete"];

/// Lists the accepted labels for `stub.primary`.
pub const PRIMARY_LABELS: &[&str] = &["yes", "no"];

/// Restricts packet attribution to sources recorded in the archive.
pub const SUBENTRY_SOURCES: &[&str] = &["psdevwiki"];

/// Lists the capability-gate analysis states.
pub const GATE_STATES: &[&str] = &["gated", "ungated", "not_analysed"];

/// Lists adjacent-pair comparison states.
pub const COMPARISON_STATES: &[&str] = &["compared", "not_compared"];

/// Lists cross-version census transition kinds.
pub const TRANSITION_KINDS: &[&str] = &[
    "added",
    "removed",
    "class_changed",
    "retargeted",
    "gate_added",
    "gate_removed",
];

/// Lists extracted-surface coverage denominators.
pub const COVERAGE_SCOPES: &[&str] = &["implemented", "total"];

/// Defines `kernel.tsv` with provenance and discovery evidence per PUP.
pub const KERNEL: TableSpec = TableSpec {
    name: "kernel",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        Column::req("kernel_elf_sha256", ColumnKind::Sha256),
        Column::req("table_base", ColumnKind::Hex64),
        Column::req("entry_width", ColumnKind::Integer),
        Column::req("entry_format", ColumnKind::Enum(ENTRY_FORMATS)),
        Column::req("entry_count", ColumnKind::Integer),
        Column::req("discovery_method", ColumnKind::Enum(DISCOVERY_METHODS)),
        Column::req("confidence", ColumnKind::Enum(DISCOVERY_CONFIDENCE)),
        Column::req("census_sha256", ColumnKind::Sha256),
        Column::req("subentry_sha256", ColumnKind::Sha256),
        Column::req("gate_sha256", ColumnKind::Sha256),
    ],
    key: &["pup_sha256"],
    regenerate: Some(CENSUS_REGENERATE),
    gate: CENSUS_GATE,
};

/// Defines `stub.tsv` with every decoded constant-error target per PUP.
pub const STUB: TableSpec = TableSpec {
    name: "stub",
    owner: OwnerClass::Extracted,
    columns: &[
        Column::req("pup_sha256", ColumnKind::Sha256).refs("kernel", "pup_sha256"),
        Column::req("descriptor", ColumnKind::Hex64),
        Column::req("target", ColumnKind::Hex64),
        Column::req("errno", ColumnKind::Hex32),
        Column::req("errno_symbol", ColumnKind::Ident),
        Column::req("references", ColumnKind::Integer),
        Column::req("primary", ColumnKind::Enum(PRIMARY_LABELS)),
    ],
    key: &["pup_sha256", "descriptor"],
    regenerate: Some(CENSUS_REGENERATE),
    gate: CENSUS_GATE,
};

/// Keeps extracted packet dispatch separate for each source PUP.
pub const SUBENTRY: TableSpec = TableSpec {
    name: "subentry",
    owner: OwnerClass::Extracted,
    columns: &[
        Column::req("pup_sha256", ColumnKind::Sha256).refs("kernel", "pup_sha256"),
        ORDINAL_ROUTE_FK,
        Column::req("selector_slot", ColumnKind::Enum(SELECTOR_SLOTS)),
        Column::req("packet", ColumnKind::Integer),
        Column::req("class", ColumnKind::Enum(CENSUS_CLASSES)),
        Column::req("target", ColumnKind::Hex64),
    ],
    key: &["pup_sha256", "ordinal", "packet"],
    regenerate: Some(CENSUS_REGENERATE),
    gate: CENSUS_GATE,
};

/// Keeps attributed packet identifiers separate from firmware extraction.
pub const SUBENTRY_ATTRIBUTION: TableSpec = TableSpec {
    name: "subentry_attribution",
    owner: OwnerClass::Attributed,
    columns: &[
        ORDINAL_ROUTE_FK,
        Column::req("selector_slot", ColumnKind::Enum(SELECTOR_SLOTS)),
        Column::req("packet", ColumnKind::Integer),
        Column::req("source", ColumnKind::Enum(SUBENTRY_SOURCES)),
        Column::req("ref", ColumnKind::Locator),
    ],
    key: &["ordinal", "selector_slot", "packet", "source"],
    regenerate: None,
    gate: CENSUS_GATE,
};

/// Defines `gate.tsv` with capability checks extracted from each PUP.
pub const CAPABILITY_GATE: TableSpec = TableSpec {
    name: "gate",
    owner: OwnerClass::Extracted,
    columns: &[
        Column::req("pup_sha256", ColumnKind::Sha256).refs("kernel", "pup_sha256"),
        ORDINAL_ROUTE_FK,
        Column::req("state", ColumnKind::Enum(GATE_STATES)),
        Column::opt("reads", ColumnKind::Ident),
        Column::opt("fail_errno", ColumnKind::Hex32),
    ],
    key: &["pup_sha256", "ordinal"],
    regenerate: Some(CENSUS_REGENERATE),
    gate: CENSUS_GATE,
};

/// Defines `presence.tsv`, the generated per-ordinal census reduction.
pub const PRESENCE: TableSpec = TableSpec {
    name: "presence",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("ordinal", ColumnKind::Integer),
        Column::opt("implemented_versions", ColumnKind::VersionList),
        Column::opt("stub_versions", ColumnKind::VersionList),
        Column::opt("absent_versions", ColumnKind::VersionList),
    ],
    key: &["ordinal"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// Defines `transitions.tsv`, the generated adjacent-version changelog.
pub const TRANSITIONS: TableSpec = TableSpec {
    name: "transitions",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("record", ColumnKind::Integer),
        Column::req("from_fw", ColumnKind::Locator).refs("firmware", "fw"),
        Column::req("to_fw", ColumnKind::Locator).refs("firmware", "fw"),
        Column::req("comparison", ColumnKind::Enum(COMPARISON_STATES)),
        Column::opt("kind", ColumnKind::Enum(TRANSITION_KINDS)),
        Column::opt("ordinal", ColumnKind::Integer).refs("route", "ordinal"),
    ],
    key: &["record"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// Defines `coverage.tsv`, the generated extracted-surface coverage report.
pub const COVERAGE: TableSpec = TableSpec {
    name: "coverage",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("scope", ColumnKind::Enum(COVERAGE_SCOPES)),
        Column::opt("extracted", ColumnKind::Integer),
        Column::opt("handled", ColumnKind::Integer),
        Column::req("versions", ColumnKind::Integer),
    ],
    key: &["scope"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// Defines each `census/fw-<version>.tsv` file.
pub const CENSUS: TableSpec = TableSpec {
    name: "census",
    owner: OwnerClass::Extracted,
    columns: &[
        Column::req("fw", ColumnKind::Locator).refs("firmware", "fw"),
        ORDINAL_ROUTE_FK,
        Column::req("class", ColumnKind::Enum(CENSUS_CLASSES)),
        Column::opt("target", ColumnKind::Hex64),
        Column::req("dispatch", ColumnKind::Enum(DISPATCH_SHAPES)),
    ],
    key: &["fw", "ordinal"],
    regenerate: Some(CENSUS_REGENERATE),
    gate: CENSUS_GATE,
};
