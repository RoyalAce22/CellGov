//! The SQL that every archive renders from its table specs.

use super::spec::{ColumnKind, TableSpec};
use super::table::NONE;

/// The sqlite3 shell version that `build.sql` targets.
pub const SQLITE_VERSION: &str = "3.53.0";

/// The comment that opens a rendered SQL file of an archive.
///
/// It names the crate that renders the file, the command that rewrites
/// it and the gate that fails on drift.
pub fn sql_banner(crate_name: &str, regenerate: &str, gate: &str) -> String {
    format!(
        "-- Rendered from {crate_name} by\n\
         --   {regenerate}\n\
         -- Do not edit by hand: {gate} fails on drift.\n"
    )
}

/// Quotes every column name so the reserved `order` name needs no special case.
fn quoted(column: &str) -> String {
    format!("\"{column}\"")
}

fn quoted_list(columns: &[&str]) -> String {
    let quoted: Vec<String> = columns.iter().map(|c| quoted(c)).collect();
    quoted.join(", ")
}

/// The `CREATE TABLE` statement of `table`: STRICT, with its checks, key
/// and references.
pub fn create_table_sql(table: &TableSpec) -> String {
    let mut lines = Vec::new();
    for column in table.columns {
        let name = quoted(column.name);
        let mut line = format!("    {name} {}", column.kind.sql_type());
        if !column.nullable {
            line.push_str(" NOT NULL");
        }
        if let ColumnKind::Enum(labels) = column.kind {
            let list: Vec<String> = labels.iter().map(|l| format!("'{l}'")).collect();
            line.push_str(&format!(" CHECK ({name} IN ({}))", list.join(", ")));
        }
        if let Some((target_table, target_column)) = column.references {
            line.push_str(&format!(
                " REFERENCES {target_table} ({})",
                quoted(target_column)
            ));
        }
        lines.push(line);
    }
    // A STRICT table refuses a null in a PRIMARY KEY column whatever
    // the column says, so a key with a nullable column is UNIQUE
    // instead. SQLite treats two nulls as distinct there; the loader
    // alone catches a repeated key with a `none` in it.
    let constraint = if table.key_is_nullable() {
        "UNIQUE"
    } else {
        "PRIMARY KEY"
    };
    lines.push(format!("    {constraint} ({})", quoted_list(table.key)));
    format!(
        "CREATE TABLE {} (\n{}\n) STRICT;\n",
        table.name,
        lines.join(",\n")
    )
}

/// The `build.sql` lines that import `file` into `table` through a
/// staging table.
///
/// `file` is the path relative to the directory the build runs in.
pub fn import_sql(table: &TableSpec, file: &str) -> String {
    let staging = format!("staging_{}", table.name);
    let names: Vec<&str> = table.columns.iter().map(|c| c.name).collect();
    let typed: Vec<String> = names
        .iter()
        .map(|n| format!("{} TEXT", quoted(n)))
        .collect();
    let selected: Vec<String> = table
        .columns
        .iter()
        .map(|column| {
            let mut expr = quoted(column.name);
            if column.nullable {
                expr = format!("NULLIF({expr}, '{NONE}')");
            }
            if column.kind == ColumnKind::Integer {
                expr = format!("CAST({expr} AS INTEGER)");
            }
            expr
        })
        .collect();
    format!(
        "\n\
             CREATE TEMP TABLE {staging} ({});\n\
             .import --ascii --colsep \"\\t\" --rowsep \"\\n\" --skip 1 {} {staging}\n\
             INSERT INTO {} ({})\n\
             SELECT {}\n\
             FROM {staging};\n\
             DROP TABLE {staging};\n",
        typed.join(", "),
        file,
        table.name,
        quoted_list(&names),
        selected.join(", "),
    )
}

#[cfg(test)]
#[path = "tests/sql_tests.rs"]
mod tests;
