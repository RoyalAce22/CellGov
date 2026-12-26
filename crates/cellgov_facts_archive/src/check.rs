//! Checks the facts tables against every row rule, including the rules that
//! read the LV1 and LV2 archives.

use std::collections::BTreeSet;

use cellgov_archive::{checked_rows, ArchiveError, Table, NONE};

use super::rows::{check_archive_tags, read_tables, FactTables, FactsError, TableTexts};
use super::spec::TAG;

/// The names that an `hcall:` or a `syscall:` tag can hold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchiveNames {
    /// The hypercall names of the LV1 archive's `hypercall.tsv`.
    pub hypercalls: BTreeSet<String>,
    /// The syscall numbers of the LV2 archive's `presence.tsv`.
    pub syscalls: BTreeSet<u64>,
}

impl ArchiveNames {
    /// Reads the names from the parsed `hypercall.tsv` and `presence.tsv`.
    ///
    /// # Errors
    ///
    /// Returns [`FactsError::Archive`] in either of these cases:
    ///
    /// - `hypercall` has no `name` column, or `presence` has no `ordinal` column.
    /// - A cell breaks a rule of its column.
    pub fn from_tables(hypercall: &Table, presence: &Table) -> Result<Self, FactsError> {
        let name = column(hypercall, "name")?;
        let ordinal = column(presence, "ordinal")?;
        let mut hypercalls = BTreeSet::new();
        for row in checked_rows(hypercall.spec, hypercall)? {
            let cell = row.text(name)?;
            if cell != NONE {
                hypercalls.insert(cell.to_string());
            }
        }
        let syscalls = checked_rows(presence.spec, presence)?
            .iter()
            .map(|row| row.integer(ordinal))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            hypercalls,
            syscalls,
        })
    }
}

fn column(table: &Table, name: &'static str) -> Result<usize, ArchiveError> {
    table
        .spec
        .columns
        .iter()
        .position(|column| column.name == name)
        .ok_or(ArchiveError::ReferenceTargetMissing {
            table: TAG.name,
            column: "tag",
            target_table: table.spec.name,
            target_column: name,
        })
}

/// Checks the facts tables against every row rule and returns their rows.
///
/// # Errors
///
/// - Whatever [`read_tables`] refuses.
/// - Whatever [`check_archive_tags`] refuses.
pub fn check_tables(
    texts: &TableTexts<'_>,
    names: &ArchiveNames,
) -> Result<FactTables, FactsError> {
    let tables = read_tables(texts)?;
    check_archive_tags(&tables.tags, &names.hypercalls, &names.syscalls)?;
    Ok(tables)
}

#[cfg(test)]
#[path = "tests/check_tests.rs"]
mod tests;
