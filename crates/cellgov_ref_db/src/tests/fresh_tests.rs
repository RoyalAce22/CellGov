use std::fs::File;
use std::time::{Duration, UNIX_EPOCH};

use super::*;
use crate::builder::{build_with, populate};
use crate::fixture::fixture;

#[test]
fn an_input_that_changes_during_the_build_makes_the_new_database_stale() {
    let root = fixture();
    let input = root.join("facts/tables/fact.tsv");
    build_with(&root, |root, path| {
        let started = fs::metadata(path).unwrap().modified().unwrap();
        populate(root, path)?;
        // The edit lands after the build read this file and before SQLite finished.
        let edited = started + Duration::from_millis(1);
        let file = File::options().write(true).open(&input).unwrap();
        file.set_modified(edited).unwrap();
        let finished = File::options().write(true).open(path).unwrap();
        finished
            .set_modified(edited + Duration::from_secs(1))
            .unwrap();
        Ok(())
    })
    .unwrap();
    assert_eq!(
        staleness(&root).unwrap(),
        Freshness::Stale(Stale::Newer(input))
    );
}

#[test]
fn ensure_replaces_only_missing_or_stale_databases_and_preserves_the_last_good_build() {
    let root = fixture();
    let invalid_root = root.join("invalid\0directory");
    assert!(matches!(
        staleness(&invalid_root),
        Err(RefDbError::Io { path, source })
            if path == db_path(&invalid_root) && source.kind() == ErrorKind::InvalidInput
    ));
    let path = db_path(&root);
    fs::write(&path, b"this is not a SQLite database").unwrap();
    assert!(matches!(
        ensure(&root),
        Err(RefDbError::Sqlite(error))
            if error.sqlite_error_code() == Some(rusqlite::ErrorCode::NotADatabase)
    ));
    assert_eq!(fs::read(&path).unwrap(), b"this is not a SQLite database");
    fs::write(&path, []).unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Stale(Stale::Schema));
    let db = Connection::open(&path).unwrap();
    db.execute_batch(
        "CREATE VIEW meta AS SELECT abs(-9223372036854775808) AS schema_version, '' AS census_files",
    )
    .unwrap();
    drop(db);
    assert!(matches!(staleness(&root), Err(RefDbError::Sqlite(_))));
    fs::remove_file(&path).unwrap();
    assert_eq!(ensure(&root).unwrap(), Freshness::Stale(Stale::Missing));
    let db = Connection::open(&path).unwrap();
    db.execute_batch("CREATE TABLE marker(i)").unwrap();
    drop(db);
    assert_eq!(ensure(&root).unwrap(), Freshness::Fresh);
    let db = Connection::open(&path).unwrap();
    db.execute("INSERT INTO marker VALUES (1)", []).unwrap();
    db.execute("INSERT INTO meta SELECT * FROM meta", [])
        .unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Stale(Stale::Schema));
    db.execute("DELETE FROM meta WHERE rowid = 2", []).unwrap();
    db.execute("UPDATE meta SET schema_version = 0", [])
        .unwrap();
    drop(db);
    assert_eq!(ensure(&root).unwrap(), Freshness::Stale(Stale::Schema));
    assert_eq!(staleness(&root).unwrap(), Freshness::Fresh);
    let files = census_files(&root, LV2.name).unwrap();
    let census = root.join("lv2").join(&files[0]);
    let extra = "census/unlisted.tsv";
    let renamed = root.join("lv2").join(extra);
    fs::rename(&census, &renamed).unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Stale(Stale::Census));
    assert!(matches!(
        ensure(&root),
        Err(RefDbError::CensusMismatch { missing, unexpected })
            if missing == files[..1] && unexpected == [extra]
    ));
    fs::rename(renamed, &census).unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Fresh);
    let built = fs::metadata(&path).unwrap().modified().unwrap();
    File::options()
        .write(true)
        .open(root.join("facts/tables/fact.tsv"))
        .unwrap()
        .set_modified(built)
        .unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Fresh);
    let newer = built + Duration::from_secs(10);
    for input in [
        root.join("facts/tables/fact.tsv"),
        root.join("lv1/sql/schema.sql"),
        census,
    ] {
        let file = File::options().write(true).open(&input).unwrap();
        file.set_modified(newer).unwrap();
        assert_eq!(
            staleness(&root).unwrap(),
            Freshness::Stale(Stale::Newer(input))
        );
        file.set_modified(UNIX_EPOCH + Duration::from_secs(1))
            .unwrap();
    }
    let input = root.join("facts/tables/fact.tsv");
    let text = fs::read_to_string(&input).unwrap();
    fs::write(&input, "invalid\n").unwrap();
    File::options()
        .write(true)
        .open(&input)
        .unwrap()
        .set_modified(newer)
        .unwrap();
    assert!(matches!(ensure(&root), Err(RefDbError::Table { path, .. }) if path == input));
    let db = Connection::open(&path).unwrap();
    let count: i64 = db
        .query_row("SELECT count(*) FROM fact", [], |r| r.get(0))
        .unwrap();
    assert_eq!(count, (text.lines().count() - 1) as i64);
    drop(db);
    fs::write(&input, &text).unwrap();
    File::options()
        .write(true)
        .open(&input)
        .unwrap()
        .set_modified(newer)
        .unwrap();
    assert_eq!(
        ensure(&root).unwrap(),
        Freshness::Stale(Stale::Newer(input.clone()))
    );
    File::options()
        .write(true)
        .open(input)
        .unwrap()
        .set_modified(UNIX_EPOCH + Duration::from_secs(1))
        .unwrap();
    assert_eq!(staleness(&root).unwrap(), Freshness::Fresh);
}
