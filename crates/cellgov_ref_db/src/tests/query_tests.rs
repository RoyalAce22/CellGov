use super::*;
use crate::fixture::fixture;

#[test]
fn raw_sql_reads_one_statement_and_refuses_writes_and_connection_changes() {
    let root = fixture();
    let db = RefDb::open(&root).unwrap();
    assert!(db.connection.is_readonly("main").unwrap());
    let writer = Connection::open(db_path(&root)).unwrap();
    writer
        .execute_batch("CREATE TABLE sample(a); INSERT INTO sample VALUES (1)")
        .unwrap();
    assert_eq!(db.sql("SELECT * FROM sample").unwrap().columns, ["a"]);
    writer
        .execute_batch("ALTER TABLE sample ADD COLUMN b DEFAULT 2")
        .unwrap();
    let read_cases = [
        (
            "SELECT ';' AS s, 3 AS n, NULL AS z, x'ff' AS b, 0.5 AS r; -- ;",
            QueryResult {
                columns: ["s", "n", "z", "b", "r"].map(String::from).to_vec(),
                rows: vec![vec![
                    Cell::Text(";".into()),
                    Cell::Integer(3),
                    Cell::Null,
                    Cell::Blob(vec![255]),
                    Cell::Real(0.5),
                ]],
            },
        ),
        (
            "SELECT * FROM sample",
            QueryResult {
                columns: vec!["a".into(), "b".into()],
                rows: vec![vec![Cell::Integer(1), Cell::Integer(2)]],
            },
        ),
        (
            "SELECT id FROM fact WHERE 0",
            QueryResult {
                columns: vec!["id".into()],
                rows: vec![],
            },
        ),
    ];
    for (sql, expected) in read_cases {
        let result = db.sql(sql).unwrap_or_else(|error| panic!("{sql}: {error}"));
        assert_eq!(result, expected, "{sql}");
    }
    assert!(matches!(
        db.sql(" -- nothing"),
        Err(RefDbError::EmptyStatement)
    ));
    assert!(matches!(
        db.sql("SELECT 1\0 WHERE 0"),
        Err(RefDbError::QueryNul { offset: 8 })
    ));
    assert!(matches!(
        db.sql("SELECT 1; /* comment */ SELECT 2"),
        Err(RefDbError::MultipleStatements)
    ));
    for sql in [
        "ATTACH ':memory:' AS other",
        "CREATE TEMP TABLE t(i)",
        "DELETE FROM fact",
        "PRAGMA query_only = OFF",
        "UPDATE meta SET schema_version=0 RETURNING *",
    ] {
        assert!(
            matches!(db.sql(sql), Err(RefDbError::WriteRefused)),
            "{sql}"
        );
    }
    assert!(matches!(
        db.sql("SELECT cast(x'ff' as TEXT)"),
        Err(RefDbError::Sqlite(_))
    ));
}
