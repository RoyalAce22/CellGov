//! The naming tables: `name.tsv`, `conflicts.tsv` and `priority.tsv`.

use super::schema::{GATE, ORDINAL_ROUTE_FK, REGENERATE};
use cellgov_archive::{Column, ColumnKind, OwnerClass, TableSpec};

/// Labels of `name.source`; `NameSource::label` pins the order.
pub const NAME_SOURCES: &[&str] = &["psdevwiki", "psl1ght", "cellgov", "non_public"];

/// Labels of `conflicts.disagreement`: how the names of one ordinal differ.
pub const DISAGREEMENTS: &[&str] = &["spelling", "name"];

/// The test that fails when the `cellgov` rows of `name.tsv` are not
/// the macro's.
pub const NAME_GATE: &str = "cellgov_name_rows_match_the_macro";

/// The command that rewrites the `cellgov` rows of `name.tsv` and
/// leaves every other row as it is.
pub const NAME_REGENERATE: &str = "CELLGOV_REGENERATE=1 cargo test -p cellgov_lv2_archive --test lv2_archive cellgov_name_rows_match_the_macro";

/// `name.tsv`: every name a committed source gives an ordinal, one
/// row per (ordinal, packet, source, name).
pub const NAME: TableSpec = TableSpec {
    name: "name",
    owner: OwnerClass::Attributed,
    columns: &[
        ORDINAL_ROUTE_FK,
        Column::opt("packet", ColumnKind::Ident),
        Column::req("name", ColumnKind::Ident),
        Column::req("source", ColumnKind::Enum(NAME_SOURCES)),
        Column::opt("ref", ColumnKind::Locator),
        Column::opt("fw_from", ColumnKind::Locator),
        Column::opt("fw_to", ColumnKind::Locator),
    ],
    key: &["ordinal", "packet", "source", "name"],
    regenerate: Some(NAME_REGENERATE),
    gate: NAME_GATE,
};

/// `conflicts.tsv`: the rows of `name.tsv` whose ordinal and packet
/// carry more than one distinct name, each tagged with how the names
/// differ.
pub const CONFLICTS: TableSpec = TableSpec {
    name: "conflicts",
    owner: OwnerClass::Generated,
    columns: &[
        ORDINAL_ROUTE_FK,
        Column::opt("packet", ColumnKind::Ident),
        Column::req("name", ColumnKind::Ident),
        Column::req("source", ColumnKind::Enum(NAME_SOURCES)),
        Column::req("disagreement", ColumnKind::Enum(DISAGREEMENTS)),
    ],
    key: &["ordinal", "packet", "source", "name"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};

/// `priority.tsv`: evidence-ranked unmodelled syscall work from title anchors.
pub const PRIORITY: TableSpec = TableSpec {
    name: "priority",
    owner: OwnerClass::Generated,
    columns: &[
        Column::req(
            "ranking",
            ColumnKind::Enum(&["title_count", "earliness", "caller_modules", "census_gap"]),
        ),
        Column::req("rank", ColumnKind::Integer),
        ORDINAL_ROUTE_FK,
        Column::req("title_count", ColumnKind::Integer),
        Column::opt("first_tick", ColumnKind::Integer),
        Column::req("caller_modules", ColumnKind::Integer),
    ],
    key: &["ranking", "rank"],
    regenerate: Some(REGENERATE),
    gate: GATE,
};
