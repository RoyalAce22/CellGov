//! The LV1 hypercall tables: `hypercall_site.tsv`,
//! `hypercall_unresolved.tsv` and `hypercall.tsv`.

use cellgov_lv2_archive::{Column, ColumnKind, OwnerClass, TableSpec, PUP_SHA256_FK};

use super::schema::{GATE, REGENERATE};

/// Rewrites the two hypercall site tables: `cellgov dev hypercall-census`
/// over every `kernel.tsv` kernel in the installed firmware.
pub const HYPERCALL_REGENERATE: &str = "CELLGOV_REGENERATE=1 cargo test -p cellgov_cli --features installed-firmware-tests --test lv2_census_firmware firmware_reextracts_byte_identical_hypercall_rows";

/// Checks the two hypercall site tables.
pub const HYPERCALL_GATE: &str = "hypercall_site_rows_are_well_formed";

/// The families `hypercall.tsv` groups the numbers into.
pub const HYPERCALL_FAMILIES: &[&str] = &[
    "console",
    "device",
    "interrupt",
    "logical_spe",
    "memory",
    "other",
    "partition",
    "repository",
    "undocumented",
    "unnamed",
];

/// The work items that answer a family's calls.
pub const HYPERCALL_LEAVES: &[&str] = &[
    "boot",
    "dispatch",
    "interrupt_delivery",
    "logical_spe",
    "repository",
    "translation",
];

/// Labels of `hypercall.name_source`; `NameSource::label` gives each one.
pub const HYPERCALL_NAME_SOURCES: &[&str] = &["header", "psdevwiki", "cellgov"];

/// Labels of `hypercall.state`; `HypercallState::label` gives each one.
pub const HYPERCALL_STATES: &[&str] = &["answered", "null_backend"];

/// Labels of `hypercall.lv1_493`; `Lv1Entry::label` gives each one.
pub const HYPERCALL_LV1_ENTRIES: &[&str] = &["handler", "invalid", "past_table"];

/// Defines `hypercall_site.tsv`: each kernel's hypercall sites, by
/// number.
pub const HYPERCALL_SITE: TableSpec = TableSpec {
    name: "hypercall_site",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        Column::req("number", ColumnKind::Integer),
        Column::req("sites", ColumnKind::IntegerList),
    ],
    key: &["pup_sha256", "number"],
    regenerate: Some(HYPERCALL_REGENERATE),
    gate: HYPERCALL_GATE,
};

/// Defines `hypercall_unresolved.tsv`: every scanned kernel, and its
/// sites whose number the scan could not prove.
pub const HYPERCALL_UNRESOLVED: TableSpec = TableSpec {
    name: "hypercall_unresolved",
    owner: OwnerClass::Extracted,
    columns: &[PUP_SHA256_FK, Column::opt("sites", ColumnKind::IntegerList)],
    key: &["pup_sha256"],
    regenerate: Some(HYPERCALL_REGENERATE),
    gate: HYPERCALL_GATE,
};

/// Defines `hypercall.tsv`: one row per number a scanned kernel calls or
/// CellGov's hypervisor answers.
pub const HYPERCALL: TableSpec = TableSpec {
    name: "hypercall",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("number", ColumnKind::Integer),
        Column::opt("name", ColumnKind::Ident),
        Column::opt("name_source", ColumnKind::Enum(HYPERCALL_NAME_SOURCES)),
        Column::opt("inputs", ColumnKind::Integer),
        Column::opt("outputs", ColumnKind::Integer),
        Column::req("family", ColumnKind::Enum(HYPERCALL_FAMILIES)),
        Column::req("leaf", ColumnKind::Enum(HYPERCALL_LEAVES)),
        Column::opt("fw", ColumnKind::VersionList),
        Column::req("sites", ColumnKind::Integer),
        Column::req("lv1_493", ColumnKind::Enum(HYPERCALL_LV1_ENTRIES)),
        Column::req("state", ColumnKind::Enum(HYPERCALL_STATES)),
    ],
    key: &["number"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};
