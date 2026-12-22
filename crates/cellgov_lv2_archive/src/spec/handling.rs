//! The handling tables: `arm.tsv`, `route.tsv` and the curated `behavior.tsv`, with their label sets.

use super::schema::{GATE, ORDINAL_ROUTE_FK, REGENERATE};
use cellgov_archive::{Column, ColumnKind, OwnerClass, TableSpec};

/// Labels of `route.route`; [`Route::label`](crate::Route::label) pins the order.
pub const ROUTE_LABELS: &[&str] = &["typed", "routed", "null_backend", "runtime_fast_path"];

/// Labels of `arm.fidelity`; `ArmFidelity::label` pins the order.
pub const FIDELITY_LABELS: &[&str] = &["modeled", "partial-state", "abi-only", "null-backend"];

/// Labels of `behavior.provenance_kind`: what a modelled behaviour rests on.
pub const PROVENANCE_KINDS: &[&str] = &[
    "citation",
    "firmware_reading",
    "console_capture",
    "non_public",
    "unestablished",
];

/// Labels for selector argument slots in dispatch tables.
pub const SELECTOR_SLOTS: &[&str] = &["r3", "r4", "r5", "r6", "r7", "r8", "r9", "r10"];

/// Labels of `behavior.exception`: the standing departures from the null backend.
pub const EXCEPTIONS: &[&str] = &["fabricated_success"];

/// `arm.tsv`: one row per dispatch arm.
pub const ARM: TableSpec = TableSpec {
    name: "arm",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("arm", ColumnKind::Ident),
        Column::req("fidelity", ColumnKind::Enum(FIDELITY_LABELS)),
        Column::opt("ordinals", ColumnKind::IntegerList),
    ],
    key: &["arm"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// `route.tsv`: one row per LV2 syscall slot.
pub const ROUTE: TableSpec = TableSpec {
    name: "route",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req("ordinal", ColumnKind::Integer),
        Column::req("route", ColumnKind::Enum(ROUTE_LABELS)),
        Column::opt("arm", ColumnKind::Ident).refs("arm", "arm"),
    ],
    key: &["ordinal"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// The test that fails when `behavior.tsv` is wrong.
pub const BEHAVIOR_GATE: &str = "behavior_rows_cover_the_handled_surface";

/// `behavior.tsv`: one curated row per typed or routed ordinal.
pub const BEHAVIOR: TableSpec = TableSpec {
    name: "behavior",
    owner: OwnerClass::Curated,
    columns: &[
        ORDINAL_ROUTE_FK,
        Column::opt("packet", ColumnKind::Ident),
        Column::opt("same_as", ColumnKind::Integer).refs("route", "ordinal"),
        Column::opt("selector_slot", ColumnKind::Enum(SELECTOR_SLOTS)),
        Column::req("provenance_kind", ColumnKind::Enum(PROVENANCE_KINDS)),
        Column::opt("provenance_ref", ColumnKind::Locator),
        Column::opt("witness", ColumnKind::Locator),
        Column::opt("exception", ColumnKind::Enum(EXCEPTIONS)),
        Column::req("arm_source", ColumnKind::Locator),
    ],
    key: &["ordinal"],
    regenerate: None,
    gate: BEHAVIOR_GATE,
};
