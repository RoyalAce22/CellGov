//! The table list and the manifest of every archive file.

use cellgov_lv2_archive::{ManifestRow, OwnerClass, TableSpec, FIRMWARE};

use super::schema::{GATE, REGENERATE};
use super::tables::{FACT, FACT_CITATION, FACT_TAG, TAG};

/// The firmware table stays under `docs/reference/lv2/` because the LV2 archive owns it.
pub const SHARED_TABLES: &[TableSpec] = &[FIRMWARE];

/// The facts tables in dependency order.
pub const TABLES: &[TableSpec] = &[TAG, FACT, FACT_CITATION, FACT_TAG];

const FIXED_FILES: &[&str] = &["README.md", "sql/schema.sql", "sql/build.sql"];

/// Lists every archive file in file-name order.
pub fn manifest() -> Vec<ManifestRow> {
    let mut rows: Vec<ManifestRow> = FIXED_FILES
        .iter()
        .map(|file| ManifestRow {
            file: (*file).to_string(),
            owner: OwnerClass::Generated,
            regenerate: Some(REGENERATE),
            gate: GATE,
        })
        .collect();
    rows.extend(TABLES.iter().map(|table| ManifestRow {
        file: table.file(),
        owner: table.owner,
        regenerate: table.regenerate,
        gate: table.gate,
    }));
    rows.sort_by(|a, b| a.file.cmp(&b.file));
    rows
}

/// Lists file names in the same order as [`manifest`].
pub fn files() -> Vec<String> {
    manifest().into_iter().map(|row| row.file).collect()
}
