//! The firmware tables: `firmware.tsv` and `pup.tsv`.

use super::schema::{Column, ColumnKind, OwnerClass, TableSpec};

/// Lists the non-null `firmware.role` labels in archive order.
///
/// A version without a role uses `none`, the null cell.
pub const FIRMWARE_ROLES: &[&str] = &["baseline", "census_reference", "final"];

/// Names the firmware-table validation test.
///
/// Each firmware version in a title manifest must have a row in this table.
pub const FIRMWARE_GATE: &str = "firmware_rows_are_well_formed";

/// Defines `firmware.tsv` with one curated row per retail firmware version.
pub const FIRMWARE: TableSpec = TableSpec {
    name: "firmware",
    owner: OwnerClass::Curated,
    columns: &[
        Column::req("fw", ColumnKind::Locator),
        Column::req("order", ColumnKind::Integer),
        Column::opt("release_date", ColumnKind::Locator),
        Column::req("priority", ColumnKind::Integer),
        Column::opt("role", ColumnKind::Enum(FIRMWARE_ROLES)),
    ],
    key: &["fw"],
    regenerate: None,
    gate: FIRMWARE_GATE,
};

/// The test that validates `pup.tsv` and its archive relations.
pub const PUP_GATE: &str = "pup_rows_are_well_formed";

/// Defines `pup.tsv` with one curated row per acquired PUP image.
pub const PUP: TableSpec = TableSpec {
    name: "pup",
    owner: OwnerClass::Curated,
    columns: &[
        Column::req("pup_sha256", ColumnKind::Sha256),
        Column::req("fw", ColumnKind::Locator).refs("firmware", "fw"),
        Column::req("size_bytes", ColumnKind::Integer),
        Column::req("image_version", ColumnKind::Locator),
        Column::req("source_note", ColumnKind::Ident),
        Column::opt("acquired", ColumnKind::Locator),
    ],
    key: &["pup_sha256"],
    regenerate: None,
    gate: PUP_GATE,
};
