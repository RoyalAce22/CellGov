//! The firmware caller tables: `caller.tsv`, `caller_unresolved.tsv` and `reach.tsv`.

use super::schema::ORDINAL_ROUTE_FK;
use cellgov_archive::{Column, ColumnKind, OwnerClass, TableSpec, PUP_SHA256_FK};

/// Refreshes the firmware caller tables from installed modules.
pub const CALLER_REGENERATE: &str =
    "cargo run --release -p cellgov_cli --features decrypt -- dev caller-census --all --output-dir docs/reference/lv2";

/// Checks the three firmware caller tables.
pub const CALLER_GATE: &str = "caller_rows_are_well_formed";

/// Defines `caller.tsv` with resolved syscall sites grouped by PUP, module, and ordinal.
pub const CALLER: TableSpec = TableSpec {
    name: "caller",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        Column::req("module", ColumnKind::Locator),
        ORDINAL_ROUTE_FK,
        Column::req("sites", ColumnKind::IntegerList),
    ],
    key: &["pup_sha256", "module", "ordinal"],
    regenerate: Some(CALLER_REGENERATE),
    gate: CALLER_GATE,
};

/// Defines `caller_unresolved.tsv` with every scanned module and its unresolved sites.
pub const CALLER_UNRESOLVED: TableSpec = TableSpec {
    name: "caller_unresolved",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        Column::req("module", ColumnKind::Locator),
        Column::opt("sites", ColumnKind::IntegerList),
    ],
    key: &["pup_sha256", "module"],
    regenerate: Some(CALLER_REGENERATE),
    gate: CALLER_GATE,
};

/// Defines `reach.tsv` with exported functions and the resolved ordinals they reach.
pub const REACH: TableSpec = TableSpec {
    name: "reach",
    owner: OwnerClass::Extracted,
    columns: &[
        PUP_SHA256_FK,
        Column::req("module", ColumnKind::Locator),
        Column::req("export_nid", ColumnKind::Integer),
        ORDINAL_ROUTE_FK,
    ],
    key: &["pup_sha256", "module", "export_nid", "ordinal"],
    regenerate: Some(CALLER_REGENERATE),
    gate: CALLER_GATE,
};
