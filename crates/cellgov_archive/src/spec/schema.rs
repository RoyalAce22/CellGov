//! The schema vocabulary: owner classes, column kinds, columns, tables and views.

/// Who writes a table, and under what discipline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnerClass {
    /// Only the census emitter writes it, from firmware bytes.
    Extracted,
    /// A drift gate renders it from code and compares the committed copy with that render.
    /// The write mode of the gate rewrites the copy.
    Generated,
    /// CellGov's own claims, loader-validated, with provenance on every row.
    Curated,
    /// Every row names the source of its fact.
    Attributed,
}

impl OwnerClass {
    /// Every class, in the order the archive document lists them.
    pub const ALL: &[OwnerClass] = &[
        OwnerClass::Extracted,
        OwnerClass::Generated,
        OwnerClass::Curated,
        OwnerClass::Attributed,
    ];

    /// The lowercase label the archive document uses.
    pub fn label(self) -> &'static str {
        match self {
            OwnerClass::Extracted => "extracted",
            OwnerClass::Generated => "generated",
            OwnerClass::Curated => "curated",
            OwnerClass::Attributed => "attributed",
        }
    }

    /// One-line meaning of the class, as the archive document states it.
    pub fn meaning(self) -> &'static str {
        match self {
            OwnerClass::Extracted => {
                "Written only by the census emitter from firmware bytes, under anchor discipline."
            }
            OwnerClass::Generated => {
                "Rendered from code; a drift gate fails when the committed copy is stale, and under CELLGOV_REGENERATE=1 writes it."
            }
            OwnerClass::Curated => {
                "CellGov's own claims, loader-validated, with provenance on every row."
            }
            OwnerClass::Attributed => {
                "Community or non-public facts, with a source on every row, never merged into extracted rows."
            }
        }
    }
}

/// The value shape of one column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    /// A decimal unsigned integer: digits only, no leading zero except in a
    /// lone `0`, at most `i64::MAX` (SQLite's INTEGER).
    Integer,
    /// One token of ASCII letters, digits and `_`.
    Ident,
    /// [`Integer`](ColumnKind::Integer) tokens joined by `,`, strictly ascending.
    IntegerList,
    /// Firmware version keys joined by `,`, strictly ascending.
    VersionList,
    /// Accepts exactly 64 lowercase hexadecimal digits.
    Sha256,
    /// Accepts `0x` followed by exactly 8 lowercase hexadecimal digits.
    Hex32,
    /// Accepts `0x` followed by exactly 16 lowercase hexadecimal digits.
    Hex64,
    /// A [`Hex64`](ColumnKind::Hex64) word, or the one label that stands
    /// for a value no source gives.
    Hex64OrLabel(&'static str),
    /// One label from a fixed set.
    Enum(&'static [&'static str]),
    /// One token of ASCII letters, digits and `_ . / : @ + -`.
    ///
    /// The archive uses this kind for file paths, test witnesses and citation references.
    Locator,
    /// Printable ASCII with no space at either end.
    Text,
}

impl ColumnKind {
    /// The SQL type the column takes in `schema.sql`.
    pub fn sql_type(self) -> &'static str {
        match self {
            ColumnKind::Integer => "INTEGER",
            ColumnKind::Ident
            | ColumnKind::IntegerList
            | ColumnKind::VersionList
            | ColumnKind::Sha256
            | ColumnKind::Hex32
            | ColumnKind::Hex64
            | ColumnKind::Hex64OrLabel(_)
            | ColumnKind::Enum(_)
            | ColumnKind::Locator
            | ColumnKind::Text => "TEXT",
        }
    }

    /// What a cell of this kind has to be, for the loader's refusal.
    pub fn describe(self) -> String {
        match self {
            ColumnKind::Integer => "a decimal integer".to_string(),
            ColumnKind::Ident => "an identifier of letters, digits and _".to_string(),
            ColumnKind::IntegerList => {
                "an ascending comma-joined list of decimal integers".to_string()
            }
            ColumnKind::VersionList => {
                "an ascending comma-joined list of firmware version keys".to_string()
            }
            ColumnKind::Sha256 => "64 lowercase hexadecimal digits".to_string(),
            ColumnKind::Hex32 => "0x plus 8 lowercase hexadecimal digits".to_string(),
            ColumnKind::Hex64 => "0x plus 16 lowercase hexadecimal digits".to_string(),
            ColumnKind::Hex64OrLabel(label) => {
                format!("0x plus 16 lowercase hexadecimal digits, or {label}")
            }
            ColumnKind::Enum(labels) => format!("one of {}", labels.join(", ")),
            ColumnKind::Locator => "a locator of letters, digits and _ . / : @ + -".to_string(),
            ColumnKind::Text => "printable ASCII text with no space at either end".to_string(),
        }
    }
}

/// One column of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Column {
    /// The header cell and the SQL column name.
    pub name: &'static str,
    /// The shape every non-null cell has.
    pub kind: ColumnKind,
    /// Whether a cell may read [`NONE`](crate::table::NONE), the SQL NULL.
    pub nullable: bool,
    /// `(table, column)` that every non-null value must exist in.
    pub references: Option<(&'static str, &'static str)>,
}

impl Column {
    /// A column that takes no null and references no table.
    pub const fn req(name: &'static str, kind: ColumnKind) -> Self {
        Self {
            name,
            kind,
            nullable: false,
            references: None,
        }
    }

    /// A column that takes the null and references no table.
    pub const fn opt(name: &'static str, kind: ColumnKind) -> Self {
        Self {
            name,
            kind,
            nullable: true,
            references: None,
        }
    }

    /// This column, with every non-null value required to exist in `table.column`.
    pub const fn refs(self, table: &'static str, column: &'static str) -> Self {
        Self {
            references: Some((table, column)),
            ..self
        }
    }
}

/// The `pup_sha256` column that references the `pup` table.
pub const PUP_SHA256_FK: Column =
    Column::req("pup_sha256", ColumnKind::Sha256).refs("pup", "pup_sha256");

/// One table of the archive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSpec {
    /// The file stem and the SQL table name.
    pub name: &'static str,
    /// Who writes the file.
    pub owner: OwnerClass,
    /// The columns, in file order.
    pub columns: &'static [Column],
    /// Primary key: rows sort by it and no two rows share it.
    pub key: &'static [&'static str],
    /// The command that rewrites the file, or the rows of it that are
    /// rendered from code; `None` for a table written by hand.
    pub regenerate: Option<&'static str>,
    /// The test that fails when the committed file is stale or wrong.
    pub gate: &'static str,
}

impl TableSpec {
    /// The path to this table file relative to the archive that owns it.
    pub fn file(&self) -> String {
        format!("tables/{}.tsv", self.name)
    }

    /// Index of each key column in [`TableSpec::columns`].
    pub fn key_indexes(&self) -> Vec<usize> {
        self.key
            .iter()
            .filter_map(|k| self.columns.iter().position(|c| c.name == *k))
            .collect()
    }

    /// Whether a key column takes [`NONE`](crate::table::NONE).
    pub fn key_is_nullable(&self) -> bool {
        self.key_indexes()
            .into_iter()
            .any(|i| self.columns[i].nullable)
    }
}

/// One row of the archive document's manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestRow {
    /// The file name under the archive directory.
    pub file: String,
    /// Who writes it.
    pub owner: OwnerClass,
    /// The command that rewrites it; `None` for a file written by hand.
    pub regenerate: Option<&'static str>,
    /// The test that fails when the committed copy is stale or wrong.
    pub gate: &'static str,
}

/// A join-only view rendered into `schema.sql`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct View {
    /// The SQL view name.
    pub name: &'static str,
    /// The `SELECT` body, a join over the tables and nothing else.
    pub select: &'static str,
}

#[cfg(test)]
#[path = "tests/column_constructor_tests.rs"]
mod column_constructor_tests;
