//! `schema.sql` and `build.sql`, rendered from the table list.

use cellgov_archive::{create_table_sql, import_sql, sql_banner};

use super::spec::{CENSUS, GATE, REGENERATE, SCHEMA_VERSION, TABLES, VIEWS};

fn banner() -> String {
    sql_banner("cellgov_lv2_archive", REGENERATE, GATE)
}

/// The `schema.sql` text: one STRICT table per spec, then the views.
pub fn schema_sql() -> String {
    let mut out = banner();
    out.push_str(&format!("\nPRAGMA user_version = {SCHEMA_VERSION};\n"));
    for table in TABLES {
        out.push('\n');
        out.push_str(&create_table_sql(table));
    }
    out.push('\n');
    out.push_str(&create_table_sql(&CENSUS));
    for view in VIEWS {
        out.push_str(&format!(
            "\nCREATE VIEW {} AS\n{};\n",
            view.name, view.select
        ));
    }
    out
}

/// Renders `build.sql` for the fixed tables and supplied census files.
///
/// The script imports through staging tables and stops at the first error.
pub fn build_sql(census_files: &[String]) -> String {
    let mut out = banner();
    out.push_str(
        "-- Run in docs/reference/lv2/: sqlite3 lv2.db < sql/build.sql\n\
         \n\
         .bail on\n\
         PRAGMA foreign_keys = ON;\n\
         .read sql/schema.sql\n",
    );
    for table in TABLES {
        out.push_str(&import_sql(table, &table.file()));
    }
    // Sorting preserves byte-deterministic output when the caller discovers
    // the per-version files in filesystem order.
    let mut census_files = census_files.to_vec();
    census_files.sort();
    for file in &census_files {
        out.push_str(&import_sql(&CENSUS, file));
    }
    out
}

#[cfg(test)]
#[path = "tests/sql_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/census_sql_tests.rs"]
mod census_tests;
