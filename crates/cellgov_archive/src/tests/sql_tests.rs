use super::*;
use crate::{Column, OwnerClass};

const NOTE: TableSpec = TableSpec {
    name: "note",
    owner: OwnerClass::Curated,
    columns: &[
        Column::req("fw", ColumnKind::Locator).refs("firmware", "fw"),
        Column::opt("order", ColumnKind::Integer),
        Column::req("role", ColumnKind::Enum(&["a", "b"])),
    ],
    key: &["fw", "role"],
    regenerate: None,
    gate: "g",
};

#[test]
fn a_spec_renders_its_table_and_its_import() {
    let nullable_key = TableSpec {
        key: &["fw", "order"],
        ..NOTE
    };
    let columns = "CREATE TABLE note (
    \"fw\" TEXT NOT NULL REFERENCES firmware (\"fw\"),
    \"order\" INTEGER,
    \"role\" TEXT NOT NULL CHECK (\"role\" IN ('a', 'b')),
";
    for (spec, constraint) in [
        (NOTE, "PRIMARY KEY (\"fw\", \"role\")"),
        (nullable_key, "UNIQUE (\"fw\", \"order\")"),
    ] {
        assert_eq!(
            create_table_sql(&spec),
            format!("{columns}    {constraint}\n) STRICT;\n")
        );
    }
    assert_eq!(
        import_sql(&NOTE, "../lv2/tables/note.tsv"),
        "
CREATE TEMP TABLE staging_note (\"fw\" TEXT, \"order\" TEXT, \"role\" TEXT);
.import --ascii --colsep \"\\t\" --rowsep \"\\n\" --skip 1 ../lv2/tables/note.tsv staging_note
INSERT INTO note (\"fw\", \"order\", \"role\")
SELECT \"fw\", CAST(NULLIF(\"order\", 'none') AS INTEGER), \"role\"
FROM staging_note;
DROP TABLE staging_note;
"
    );
}
