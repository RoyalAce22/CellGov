//! The facts tables: `tag.tsv`, `fact.tsv`, `fact_citation.tsv` and
//! `fact_tag.tsv`.

use cellgov_lv2_archive::{Column, ColumnKind, OwnerClass, TableSpec};

use super::schema::ROW_GATE;

/// Labels of `fact.evidence`: the kind of source that a fact rests on.
///
/// - `disasm`: a read of a firmware image with `cellgov dev disasm`.
/// - `capture`: a capture of the reference console.
/// - `census`: a constant of a census table, such as
///   `DEVICE_REGISTER_READS`.
/// - `outside`: a source outside the repository, named by its file and
///   function.
/// - `image_search`: a search of a whole image.
/// - `document`: a page of a manual or a paper.
pub const EVIDENCE: &[&str] = &[
    "disasm",
    "capture",
    "census",
    "outside",
    "image_search",
    "document",
];

/// Labels of `fact.status`.
///
/// - `current`: the fact holds, and one or more citation rows give its
///   source.
/// - `stated`: the fact has no source yet, and no citation row.
/// - `withdrawn`: a read showed the fact wrong; `replaced_by` names the
///   fact that holds instead.
pub const STATUSES: &[&str] = &["current", "stated", "withdrawn"];

/// The kinds of a tag, the part before its `:`.
///
/// - `image`: a firmware image, as a firmware tag names it.
/// - `hcall`: a hypercall, by its name in the LV1 archive's
///   `hypercall.tsv`.
/// - `syscall`: an LV2 syscall, by its number in the LV2 archive's
///   `presence.tsv`.
/// - `unit`: a hardware unit.
/// - `topic`: any other subject.
pub const TAG_KINDS: &[&str] = &["image", "hcall", "syscall", "unit", "topic"];

const FACT_ID: Column = Column::req("fact_id", ColumnKind::Locator).refs("fact", "id");

/// Defines `tag.tsv`: each tag and what it stands for.
pub const TAG: TableSpec = TableSpec {
    name: "tag",
    owner: OwnerClass::Curated,
    columns: &[
        Column::req("tag", ColumnKind::Locator),
        Column::req("description", ColumnKind::Text),
    ],
    key: &["tag"],
    regenerate: None,
    gate: ROW_GATE,
};

/// Defines `fact.tsv`: one row for each fact.
pub const FACT: TableSpec = TableSpec {
    name: "fact",
    owner: OwnerClass::Curated,
    columns: &[
        Column::req("id", ColumnKind::Locator),
        Column::opt("fw", ColumnKind::Locator).refs("firmware", "fw"),
        Column::opt("image", ColumnKind::Locator),
        Column::opt("address", ColumnKind::Locator),
        Column::req("evidence", ColumnKind::Enum(EVIDENCE)),
        Column::req("status", ColumnKind::Enum(STATUSES)),
        Column::opt("replaced_by", ColumnKind::Locator).refs("fact", "id"),
        Column::req("text", ColumnKind::Text),
    ],
    key: &["id"],
    regenerate: None,
    gate: ROW_GATE,
};

/// Defines `fact_citation.tsv`: each source of a fact, one row each.
pub const FACT_CITATION: TableSpec = TableSpec {
    name: "fact_citation",
    owner: OwnerClass::Curated,
    columns: &[FACT_ID, Column::req("citation", ColumnKind::Text)],
    key: &["fact_id", "citation"],
    regenerate: None,
    gate: ROW_GATE,
};

/// Defines `fact_tag.tsv`: each tag of a fact, one row each.
pub const FACT_TAG: TableSpec = TableSpec {
    name: "fact_tag",
    owner: OwnerClass::Curated,
    columns: &[
        FACT_ID,
        Column::req("tag", ColumnKind::Locator).refs("tag", "tag"),
    ],
    key: &["fact_id", "tag"],
    regenerate: None,
    gate: ROW_GATE,
};
