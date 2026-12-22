//! Reference command tests use a scratch directory because they replace archive inputs.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::process::{Command, Output};
use std::time::UNIX_EPOCH;

use cellgov_ref_db::{db_path, populate_fixture};
use cellgov_testkit::scratch::scratch_labeled;
use serde_json::{json, Value};

fn command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cellgov"));
    command.current_dir(root).args(["dev", "ref"]).args(args);
    command
}

fn run(root: &Path, args: &[&str]) -> Output {
    command(root, args).output().unwrap()
}

#[derive(Debug, serde::Deserialize, PartialEq)]
struct ResultSet {
    format_version: u32,
    columns: Vec<String>,
    rows: Vec<Vec<Value>>,
}

impl ResultSet {
    fn column(&self, name: &str) -> Vec<&Value> {
        let index = self.columns.iter().position(|c| c == name).unwrap();
        self.rows.iter().map(|row| &row[index]).collect()
    }
}

fn query(root: &Path, args: &[&str]) -> ResultSet {
    let out = run(root, &[args, &["--format", "json"]].concat());
    assert_eq!(
        out.status.code(),
        Some(0),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let result: ResultSet = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(result.format_version, 1);
    result
}

const FIRST: &str = "hw.ppu.kernel_partition.1";
const SECOND: &str = "hw.ppu.kernel_partition.2";

#[test]
fn reference_commands_build_query_and_refresh_the_archives_and_refuse_sql_writes() {
    let root = scratch_labeled("dev_ref");
    let reference = root.join("docs/reference");
    populate_fixture(&reference);
    let path = db_path(&reference);
    assert!(!path.exists());
    check_lv1(&root, &reference);
    assert!(path.is_file());
    check_lv2(&root, &reference);
    check_facts(&root, &reference);
    check_sql(&root);
    check_withdrawal(&root, &reference);
}

fn check_lv1(root: &Path, reference: &Path) {
    let read = |args: &[&str]| query(root, args);
    let calls = read(&["lv1", "list", "--fw", "3.21", "--state", "answered"]);
    assert!(calls.column("name").contains(&&json!("allocate_memory")));
    assert!(calls.column("state").iter().all(|v| **v == "answered"));
    for args in [
        &["lv1", "find", "--fw", "1.50,1.94"][..],
        &["lv1", "find", "0x27fee4", "--fw", "4.93"],
        &["lv1", "list", "--fw", "4.92,4.93"],
        &["lv1", "list", "--repository", "--fw", "1.50,1.94"],
        &["lv1", "show", "1.00000000000000001"],
    ] {
        assert!(read(args).rows.is_empty(), "{args:?}");
    }
    let call = read(&["lv1", "show", "allocate_memory"]);
    for key in ["0", "00"] {
        assert_eq!(call, read(&["lv1", "show", key]), "{key}: hypercall");
    }
    let sites = fs::read_to_string(reference.join("lv1/tables/hypercall_site.tsv")).unwrap();
    let first_sites = sites.lines().nth(1).unwrap().split('\t').nth(2).unwrap();
    assert_eq!(call.column("sites"), [&json!(first_sites)]);
    let found = read(&["lv1", "find", "0x800000000027fee4", "--fw", "3.21"]);
    assert_eq!(found.column("sites"), call.column("sites"));
    let nodes = read(&["lv1", "list", "--repository", "--fw", "4.93"]);
    assert!(nodes.column("node").contains(&&json!("be.0.clock")));
    let node = read(&["lv1", "show", "--repository", "be.0.clock"]);
    assert_eq!(node.column("state"), [&Value::Null, &json!("answered")]);
}

fn check_lv2(root: &Path, reference: &Path) {
    let read = |args: &[&str]| query(root, args);
    let slots = read(&["lv2", "list", "--fw", "4.93", "--fidelity", "modeled"]);
    let pid = read(&["lv2", "find", "GETPID", "--fw", "4.93"]);
    assert_eq!(pid.column("names"), [&json!("sys_process_getpid")]);
    assert_eq!(pid.column("class"), [&json!("implemented")]);
    assert!(slots.rows.contains(&pid.rows[0]));
    assert!(slots.column("fidelity").iter().all(|v| **v == "modeled"));
    let slot = read(&["lv2", "show", "1"]);
    for key in ["01", "sys_process_getpid"] {
        assert_eq!(slot, read(&["lv2", "show", key]), "{key}: syscall slot");
    }
    assert!(read(&["lv2", "show", "1.00000000000000001"])
        .rows
        .is_empty());
    assert!(slot.column("fw").contains(&&json!("4.93")));
    assert!(slot.column("arm_source").iter().all(|v| v.is_string()));
    for (flag, table) in [("--firmware", "firmware.tsv"), ("--pups", "pup.tsv")] {
        let versions = read(&["lv2", "list", flag, "--fw", "4.93"]);
        assert_eq!(versions.column("fw"), [&json!("4.93")], "{flag}: firmware");
        let source = fs::read_to_string(reference.join("lv2/tables").join(table)).unwrap();
        let columns: Vec<_> = source.lines().next().unwrap().split('\t').collect();
        assert_eq!(versions.columns, columns, "{flag}: columns from {table}");
    }
}

fn check_facts(root: &Path, reference: &Path) {
    let read = |args: &[&str]| query(root, args);
    let facts = read(&[
        "facts", "list", "--image", "lv1", "--fw", "4.93", "--tag", "unit:ppu",
    ]);
    assert!(facts.column("id").contains(&&json!(FIRST)));
    let fact = read(&["facts", "show", FIRST]);
    let citations = fs::read_to_string(reference.join("facts/tables/fact_citation.tsv")).unwrap();
    let cite = citations
        .lines()
        .find_map(|s| s.strip_prefix(FIRST)?.strip_prefix('\t'))
        .unwrap();
    assert_eq!(fact.column("citations"), [&json!(cite)]);
    assert_eq!(
        fact.column("tags"),
        [&json!(
            "image:lv1 | topic:hw.ppu.kernel_partition | unit:ppu"
        )]
    );
    for (address, expected) in [
        ("0x2c47a4", &[&json!(FIRST)][..]),
        ("0x2c47ac-0x2c47bc", &[&json!(FIRST), &json!(SECOND)]),
        (
            "0x80000000002c47ac-0x80000000002c47bc",
            &[&json!(FIRST), &json!(SECOND)],
        ),
    ] {
        assert_eq!(
            read(&["facts", "find", address]).column("id"),
            expected,
            "{address}: fact IDs"
        );
    }
    for address in ["0x180-0x100", "0x180-0x8000000000000180"] {
        let out = run(root, &["facts", "find", address]);
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{address}: {diagnostic}");
        assert!(out.stdout.is_empty(), "{address}: unexpected result");
        assert!(
            diagnostic.contains("expected an ascending address range with the same high bit"),
            "{address}: {diagnostic}"
        );
    }
}

fn check_sql(root: &Path) {
    let read = |args: &[&str]| query(root, args);
    let join = read(&[
        "sql",
        "SELECT h.name, f.id FROM hypercall h
        JOIN ref_key k ON k.kind='hcall' AND k.source='facts' AND k.lo=h.number
        JOIN fact f ON f.id=k.row_key WHERE f.id='lv1.device_bus.allocate_device_dma_region.1'",
    ]);
    assert_eq!(
        join.rows,
        [vec![
            json!("allocate_device_dma_region"),
            json!("lv1.device_bus.allocate_device_dma_region.1")
        ]]
    );
    let values = read(&[
        "sql",
        "SELECT NULL AS a, 1 AS a, 0.5 AS b, x'0aff' AS c, 1e999 AS d, -1e999 AS e",
    ]);
    assert_eq!(values.columns, ["a", "a", "b", "c", "d", "e"]);
    assert_eq!(
        values.rows,
        [vec![
            Value::Null,
            json!(1),
            json!(0.5),
            json!("0x0aff"),
            json!("inf"),
            json!("-inf")
        ]]
    );
    let out = run(root, &["sql", "DELETE FROM fact"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    assert_eq!(
        read(&["facts", "show", FIRST]).column("id"),
        [&json!(FIRST)]
    );
    let text = run(root, &["sql", "SELECT 1 AS n, NULL AS z"]);
    assert_eq!(text.status.code(), Some(0));
    assert_eq!(text.stdout, b"n\tz\n1\tNULL\n");

    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let closed = command(root, &["sql", "SELECT 1", "--format", "json"])
        .stdout(writer)
        .output()
        .unwrap();
    assert_eq!(closed.status.code(), Some(141));
    assert!(closed.stderr.is_empty());
}

fn check_withdrawal(root: &Path, reference: &Path) {
    let read = |args: &[&str]| query(root, args);
    let table = reference.join("facts/tables/fact.tsv");
    let source = fs::read_to_string(&table).unwrap();
    let row = source
        .lines()
        .find(|s| s.split('\t').next() == Some(FIRST))
        .unwrap();
    let withdrawn = row.replace("\tcurrent\tnone\t", &format!("\twithdrawn\t{SECOND}\t"));
    fs::write(table, source.replace(row, &withdrawn)).unwrap();
    fs::File::options()
        .write(true)
        .open(db_path(reference))
        .unwrap()
        .set_modified(UNIX_EPOCH)
        .unwrap();
    assert!(read(&["facts", "show", FIRST]).rows.is_empty());
    let replaced = read(&["facts", "show", FIRST, "--all"]);
    assert_eq!(replaced.column("replaced_by"), [&json!(SECOND)]);
    let list = ["facts", "list", "--tag", "topic:hw.ppu.kernel_partition"];
    assert!(!read(&list).column("id").contains(&&json!(FIRST)));
    assert!(read(&[&list[..], &["--all"]].concat())
        .column("id")
        .contains(&&json!(FIRST)));
    assert!(read(&["facts", "find", "0x2c47a4"]).rows.is_empty());
    assert_eq!(
        read(&["facts", "find", "0x2c47a4", "--all"]).column("id"),
        [&json!(FIRST)]
    );
}
