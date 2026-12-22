use super::*;
use crate::fixture::{fixture, reference};
use crate::{RefDb, KERNEL_BASE};

// The standalone archive scripts use SQLite shell commands that rusqlite cannot run.
fn standalone(root: &Path, source: &str) -> Connection {
    let db = Connection::open_in_memory().unwrap();
    let script = fs::read_to_string(reference().join(source).join("sql/build.sql")).unwrap();
    let dir = root.join(source);
    let mut sql = String::new();
    for line in script.lines() {
        if line == ".bail on" {
            continue;
        }
        if let Some(file) = line.strip_prefix(".read ") {
            sql.push_str(&fs::read_to_string(dir.join(file)).unwrap());
        } else if line.starts_with(".import ") {
            db.execute_batch(&sql).unwrap();
            sql.clear();
            let mut words = line.split_whitespace().rev();
            let staging = words.next().unwrap();
            let input = fs::read_to_string(dir.join(words.next().unwrap())).unwrap();
            let columns = input.lines().next().unwrap().split('\t').count();
            let placeholders = vec!["?"; columns].join(",");
            let mut insert = db
                .prepare(&format!("INSERT INTO {staging} VALUES ({placeholders})"))
                .unwrap();
            for line in input.lines().skip(1) {
                insert.execute(params_from_iter(line.split('\t'))).unwrap();
            }
        } else {
            sql.push_str(line);
            sql.push('\n');
        }
    }
    db.execute_batch(&sql).unwrap();
    db
}

#[test]
fn every_source_table_matches_its_standalone_build_script() {
    let root = fixture();
    let path = root.join("facts/tables/fact.tsv");
    let mut facts = fs::read_to_string(&path).unwrap();
    facts.push_str(
        "zzz.test.1\tnone\tnone\tnone\tcapture\twithdrawn\tzzz.test.2\tOld fact.\n\
         zzz.test.2\tnone\tnone\tnone\tcapture\tcurrent\tnone\tNew fact.\n",
    );
    fs::write(&path, &facts).unwrap();
    build(&root).unwrap();
    for source in SOURCES {
        let db = standalone(&root, source.name);
        db.execute("ATTACH ? AS shared", [db_path(&root).to_str().unwrap()])
            .unwrap();
        let mut list = db
            .prepare("SELECT name FROM main.sqlite_schema WHERE type='table'")
            .unwrap();
        let tables: Vec<String> = list
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            tables.len(),
            source.own.len() + source.borrowed.len() + usize::from(source.census)
        );
        for name in tables {
            let sql = format!(
                "SELECT (SELECT count(*) FROM main.{name}) = (SELECT count(*) FROM shared.{name})
                AND NOT EXISTS (SELECT * FROM main.{name} EXCEPT SELECT * FROM shared.{name})
                AND NOT EXISTS (SELECT * FROM shared.{name} EXCEPT SELECT * FROM main.{name})"
            );
            assert!(
                db.query_row(&sql, [], |r| r.get::<_, bool>(0)).unwrap(),
                "{}.{name}",
                source.name
            );
        }
    }
    fs::write(path, facts.replacen("zzz.test.2", "zzz.missing", 1)).unwrap();
    assert!(matches!(
        build(&root),
        Err(RefDbError::Sqlite(error))
            if error.sqlite_error_code() == Some(rusqlite::ErrorCode::ConstraintViolation)
    ));
}

#[test]
fn fact_keys_join_the_two_censuses_by_range_number_firmware_and_tag() {
    let root = fixture();
    let sites = fs::read_to_string(root.join("lv1/tables/hypercall_site.tsv")).unwrap();
    let site: u64 = sites
        .lines()
        .nth(1)
        .unwrap()
        .split('\t')
        .nth(2)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let start = site + KERNEL_BASE;
    let path = root.join("facts/tables/fact.tsv");
    let mut facts = fs::read_to_string(&path).unwrap();
    facts.push_str(&format!(
        "zzz.test.range\tnone\tlv2_kernel\t0x{:x}-0x{:x}\tdisasm\tcurrent\tnone\tTest interval.\n",
        start - 1,
        start + 1
    ));
    fs::write(path, facts).unwrap();
    let db = RefDb::open(&root).unwrap();
    let address_predicate = format!(
        "a.row_key='zzz.test.range' AND b.lo = {site} AND b.hi = {site}
         AND a.lo + 1 = b.lo AND a.hi - 1 = b.hi AND a.lo <= b.hi AND b.lo <= a.hi"
    );
    for (kind, source, table, predicate) in [
        ("address", "lv1", "hypercall_site", address_predicate.as_str()),
        ("fw", "lv2", "firmware", "a.value = b.value AND a.value = b.row_key"),
        ("hcall", "lv1", "hypercall", "a.lo = b.lo AND a.value = b.row_key AND EXISTS (SELECT 1 FROM hypercall h JOIN fact_tag t ON t.tag='hcall:' || h.name WHERE h.number=b.lo AND t.fact_id=a.row_key)"),
        ("syscall", "lv2", "route", "a.lo = b.lo AND a.value = b.row_key AND EXISTS (SELECT 1 FROM fact_tag t WHERE t.tag='syscall:' || b.lo AND t.fact_id=a.row_key)"),
        ("tag", "lv1", "hypercall", "a.value = b.value AND a.value LIKE 'hcall:%'"),
    ] {
        let sql = format!(r#"SELECT EXISTS (SELECT 1 FROM ref_key a JOIN ref_key b ON a.kind=b.kind
            WHERE a.kind='{kind}' AND a.source='facts' AND a."table"='fact'
              AND b.source='{source}' AND b."table"='{table}' AND {predicate})"#);
        assert_eq!(db.sql(&sql).unwrap().rows, [[crate::Cell::Integer(1)]], "{kind}");
    }
    drop(db);
    let tags_path = root.join("facts/tables/tag.tsv");
    let tags = fs::read_to_string(&tags_path).unwrap();
    let mut rows: Vec<_> = tags.lines().skip(1).collect();
    rows.push("syscall:0368\tAn unassigned tag.");
    rows.sort_unstable();
    let bad_tags = format!("tag\tdescription\n{}\n", rows.join("\n"));
    let calls_path = root.join("lv1/tables/hypercall.tsv");
    let calls = fs::read_to_string(&calls_path).unwrap();
    let bad_calls = format!(
        "{calls}9999\twrite_htab_entry\tcellgov\tnone\tnone\tother\tboot\tnone\t0\tpast_table\tnull_backend\n",
    );
    let invalid_keys = [
        (
            ("hypercall", "9999", "name", "write_htab_entry"),
            (calls_path, calls, bad_calls),
        ),
        (
            ("tag", "syscall:0368", "tag", "syscall:0368"),
            (tags_path, tags, bad_tags),
        ),
    ];
    for (expected, (path, original, invalid)) in invalid_keys {
        fs::write(&path, invalid).unwrap();
        let result = build(&root);
        assert!(
            matches!(
                &result,
                Err(RefDbError::BadKey { table, row_key, column, value, .. })
                    if (*table, row_key.as_str(), *column, value.as_str()) == expected
            ),
            "{} {}: {result:?}",
            expected.0,
            expected.1
        );
        fs::write(path, original).unwrap();
    }
}
