//! The LV1 repository tables: `repository_read.tsv` and
//! `repository.tsv`.

use cellgov_lv2_archive::{Column, ColumnKind, OwnerClass, TableSpec, PUP_SHA256_FK};

use super::schema::{GATE, REGENERATE};

/// Rewrites `repository_read.tsv`: `cellgov dev repository-census` over
/// each logged firmware's stored kernel.
pub const REPOSITORY_REGENERATE: &str = "CELLGOV_REGENERATE=1 cargo test -p cellgov_cli --features installed-firmware-tests --test repository_census_firmware";

/// Checks `repository_read.tsv` against the node table.
pub const REPOSITORY_GATE: &str = "repository_rows_are_well_formed";

/// The firmware versions whose kernel boots `repository_read.tsv` logs.
///
/// The 1.50, 1.94 and 3.70 kernels call the console construct, hypercall
/// 105, before their first repository read. CellGov refuses that call
/// there, so those boots log no read:
/// - At 3.70, lv1's image holds the console gate at 0. The worker then
///   looks up a name in a table that lv1 fills at run time, so the image
///   does not give the answer.
/// - At 1.50 and 1.94, lv1's worker reads no gate. It constructs a
///   console from the state of the partition, which CellGov does not model.
pub const REPOSITORY_LOGGED_FIRMWARE: &[&str] = &["4.93"];

/// Labels of `repository_read.state`.
pub const REPOSITORY_READ_STATES: &[&str] = &["answered", "refused"];

/// Labels of `repository_read.basis`: what gave the first read's answer,
/// or why the hypervisor refused it.
pub const REPOSITORY_READ_BASES: &[&str] = &[
    "node",
    "site",
    "absent",
    "registration",
    "unsourced",
    "unlisted_site",
    "return_refused",
];

/// Labels of `repository.source`: the classes of source a node value may
/// cite.
pub const REPOSITORY_SOURCES: &[&str] = &["cellgov", "console", "linux", "psdevwiki"];

/// The `repository.v2` cell of a node whose source does not observe the
/// second value.
pub const REPOSITORY_UNOBSERVED: &str = "unobserved";

const fn key_word(name: &'static str) -> Column {
    Column::req(name, ColumnKind::Hex64)
}

const LPAR: Column = Column::req("lpar", ColumnKind::Hex64);

const NODE: Column = Column::req("node", ColumnKind::Locator);

/// Defines `repository_read.tsv`: each logged kernel boot's repository
/// reads, one row per key.
pub const REPOSITORY_READ: TableSpec = TableSpec {
    name: "repository_read",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        LPAR,
        key_word("n1"),
        key_word("n2"),
        key_word("n3"),
        key_word("n4"),
        NODE,
        Column::req("first", ColumnKind::Integer),
        Column::req("pc", ColumnKind::Hex64),
        Column::req("lr", ColumnKind::Hex64),
        Column::req("registered", ColumnKind::Hex64),
        Column::req("state", ColumnKind::Enum(REPOSITORY_READ_STATES)),
        Column::req("basis", ColumnKind::Enum(REPOSITORY_READ_BASES)),
        Column::opt("v1", ColumnKind::Hex64),
        Column::opt("v2", ColumnKind::Hex64),
    ],
    key: &["pup_sha256", "lpar", "n1", "n2", "n3", "n4"],
    regenerate: Some(REPOSITORY_REGENERATE),
    gate: REPOSITORY_GATE,
};

/// Defines `repository.tsv`: one row per node CellGov's hypervisor
/// serves, with its values, the firmware it serves them to and its source.
pub const REPOSITORY: TableSpec = TableSpec {
    name: "repository",
    owner: OwnerClass::Generated,
    columns: &[
        LPAR,
        key_word("n1"),
        key_word("n2"),
        key_word("n3"),
        key_word("n4"),
        NODE,
        key_word("v1"),
        Column::req("v2", ColumnKind::Hex64OrLabel(REPOSITORY_UNOBSERVED)),
        Column::req("fw", ColumnKind::VersionList),
        Column::req("source", ColumnKind::Enum(REPOSITORY_SOURCES)),
        Column::req("citation", ColumnKind::Locator),
        Column::opt("section", ColumnKind::Locator),
    ],
    key: &["lpar", "n1", "n2", "n3", "n4", "fw"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};
