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

/// The status of a fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The fact holds, and one or more citation rows give its source.
    Current,
    /// The fact has no source yet, and no citation row.
    Stated,
    /// A read showed the fact wrong, and another fact replaces it.
    Withdrawn,
}

impl Status {
    /// The label in `fact.status`.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Current => "current",
            Self::Stated => "stated",
            Self::Withdrawn => "withdrawn",
        }
    }

    pub(crate) fn from_label(label: &str) -> Option<Self> {
        [Self::Current, Self::Stated, Self::Withdrawn]
            .into_iter()
            .find(|status| status.label() == label)
    }
}

/// The labels from [`Status`] that the archive accepts in `fact.status`.
pub const STATUSES: &[&str] = &[
    Status::Current.label(),
    Status::Stated.label(),
    Status::Withdrawn.label(),
];

/// The subject a tag names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TagKind {
    /// An LV1 hypercall name from `hypercall.tsv`.
    Hypercall,
    /// A firmware image name in the form that a firmware citation uses.
    Image,
    /// An LV2 syscall number from `presence.tsv`.
    Syscall,
    /// Any other subject.
    Topic,
    /// A hardware unit.
    Unit,
}

impl TagKind {
    /// The part of a tag before the colon.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Hypercall => "hcall",
            Self::Syscall => "syscall",
            Self::Unit => "unit",
            Self::Topic => "topic",
        }
    }

    pub(crate) fn from_label(label: &str) -> Option<Self> {
        [
            Self::Image,
            Self::Hypercall,
            Self::Syscall,
            Self::Unit,
            Self::Topic,
        ]
        .into_iter()
        .find(|kind| kind.label() == label)
    }
}

/// The labels from [`TagKind`] that can precede the colon in a tag.
pub const TAG_KINDS: &[&str] = &[
    TagKind::Image.label(),
    TagKind::Hypercall.label(),
    TagKind::Syscall.label(),
    TagKind::Unit.label(),
    TagKind::Topic.label(),
];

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

/// Defines `fact_citation.tsv` with one row per source for each fact.
pub const FACT_CITATION: TableSpec = TableSpec {
    name: "fact_citation",
    owner: OwnerClass::Curated,
    columns: &[FACT_ID, Column::req("citation", ColumnKind::Text)],
    key: &["fact_id", "citation"],
    regenerate: None,
    gate: ROW_GATE,
};

/// Defines `fact_tag.tsv` with one row per tag for each fact.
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
