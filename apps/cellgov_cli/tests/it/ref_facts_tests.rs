//! The commands that write the facts tables run on a scratch copy of the committed tables.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use cellgov_ref_db::{db_path, populate_fixture};
use cellgov_testkit::scratch::{scratch_labeled, ScratchDir};

const TABLES: [&str; 4] = ["tag.tsv", "fact.tsv", "fact_citation.tsv", "fact_tag.tsv"];

const FIRST: &str = "hw.ppu.kernel_partition.1";
const SECOND: &str = "hw.ppu.kernel_partition.2";
/// Sorts between [`FIRST`] and [`SECOND`].
const NEW: &str = "hw.ppu.kernel_partition.1_new";

struct Checkout(ScratchDir);

impl Checkout {
    fn new() -> Self {
        let root = scratch_labeled("dev_ref_facts");
        populate_fixture(&root.join("docs/reference"));
        Self(root)
    }

    fn table(&self, name: &str) -> PathBuf {
        self.0.join("docs/reference/facts/tables").join(name)
    }

    fn tables(&self) -> [String; 4] {
        TABLES.map(|name| fs::read_to_string(self.table(name)).unwrap())
    }

    fn spawn(&self, args: &[&str], stdin: &str) -> Child {
        let mut child = Command::new(env!("CARGO_BIN_EXE_cellgov"))
            .current_dir(&*self.0)
            .args(["dev", "ref", "facts"])
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        // A command that refuses its arguments can close the pipe first.
        let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
        child
    }

    fn run(&self, args: &[&str], stdin: &str) -> Output {
        self.spawn(args, stdin).wait_with_output().unwrap()
    }

    fn succeed(&self, args: &[&str], stdin: &str) -> String {
        let out = self.run(args, stdin);
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {diagnostic}");
        String::from_utf8(out.stdout).unwrap()
    }
}

/// `before` with `row` on the line after the last line that starts with `after`.
fn with_row(before: &str, after: &str, row: &str) -> String {
    let mut lines: Vec<&str> = before.lines().collect();
    let at = lines.iter().rposition(|l| l.starts_with(after)).unwrap() + 1;
    lines.insert(at, row);
    lines.iter().map(|line| format!("{line}\n")).collect()
}

fn replaced(before: &str, old: &str, new: &str) -> String {
    assert_eq!(before.matches(old).count(), 1, "{old:?}");
    before.replacen(old, new, 1)
}

#[test]
fn the_commands_write_the_rows_and_keep_every_other_byte() {
    let checkout = Checkout::new();
    let [tag, fact, cite, fact_tag] = checkout.tables();
    let text = "The handler's `r3` check reads \"HID4\" first.";
    let sources = checkout.0.join("sources.txt");
    fs::write(&sources, "`FIRST_READ`\r\n`SECOND_READ`\r\n").unwrap();

    let written = checkout.succeed(
        &["tag", "add", "topic:zz.new", "--description", "A new tag."],
        "",
    );
    assert_eq!(
        written,
        "changed\ttable\ntopic:zz.new\tdocs/reference/facts/tables/tag.tsv\n"
    );
    let tag = with_row(&tag, "topic:", "topic:zz.new\tA new tag.");

    checkout.succeed(
        &[
            "add",
            NEW,
            "--text-file",
            "-",
            "--evidence",
            "disasm",
            "--fw",
            "4.93",
            "--image",
            "lv1",
            "--address",
            "0x2c47ac",
            "--cite-file",
            sources.to_str().unwrap(),
            "--tag",
            "topic:zz.new",
        ],
        &format!("{text}\n"),
    );
    let row = format!("{NEW}\t4.93\tlv1\t0x2c47ac\tdisasm\tcurrent\tnone\t{text}");
    let fact = with_row(&fact, FIRST, &row);
    let second = format!("{NEW}\t`SECOND_READ`");
    let cite = with_row(&cite, FIRST, &second);
    let cite = with_row(
        &cite,
        &format!("{FIRST}\t"),
        &format!("{NEW}\t`FIRST_READ`"),
    );
    let fact_tag = with_row(&fact_tag, FIRST, &format!("{NEW}\ttopic:zz.new"));
    assert_eq!(
        checkout.tables(),
        [tag.clone(), fact.clone(), cite.clone(), fact_tag.clone()]
    );
    assert!(checkout.succeed(&["show", NEW], "").contains(text));

    checkout.succeed(
        &[
            "edit",
            NEW,
            "--text",
            "The check runs last.",
            "--remove-cite",
            "`SECOND_READ`",
        ],
        "",
    );
    let fact = replaced(&fact, text, "The check runs last.");
    let cite = replaced(&cite, &format!("{second}\n"), "");
    assert_eq!(
        checkout.tables(),
        [tag.clone(), fact.clone(), cite.clone(), fact_tag.clone()]
    );

    checkout.succeed(&["withdraw", FIRST, "--replaced-by", NEW], "");
    checkout.succeed(&["withdraw", NEW, "--replaced-by", SECOND], "");
    let fact: String = fact
        .lines()
        .map(|line| {
            let id = line.split('\t').next().unwrap();
            let live = "\tcurrent\tnone\t";
            let row = if [FIRST, NEW].contains(&id) {
                replaced(line, live, &format!("\twithdrawn\t{SECOND}\t"))
            } else {
                line.to_string()
            };
            row + "\n"
        })
        .collect();
    assert_eq!(checkout.tables(), [tag, fact, cite, fact_tag]);

    let counts: String = TABLES
        .iter()
        .zip(checkout.tables())
        .map(|(name, text)| {
            let table = name.strip_suffix(".tsv").unwrap();
            format!("{table}\t{}\n", text.lines().count() - 1)
        })
        .collect();
    assert_eq!(
        checkout.succeed(&["check"], ""),
        format!("table\trows\n{counts}")
    );
}

#[test]
fn a_refused_command_changes_no_file() {
    let checkout = Checkout::new();
    let add = |id, text| ["add", id, "--text", text, "--evidence", "disasm"];
    let cited = |id, text| [&add(id, text)[..], &["--cite", "`READ`"]].concat();
    let cases: [(Vec<&str>, i32, &str); 9] = [
        (cited(FIRST, "A."), 1, "fact.tsv already holds this id"),
        (cited("Bad.id", "A."), 1, "\"Bad.id\" is not a fact id"),
        (
            cited(NEW, "A `topic:zz.new` read."),
            1,
            "tag \"topic:zz.new\" is absent from tag.tsv",
        ),
        (cited(NEW, "One.\nTwo."), 1, "column text: \"One.\\nTwo.\""),
        (add(NEW, "A.").to_vec(), 2, "--cite"),
        (vec!["edit", FIRST], 2, "required"),
        (
            vec!["edit", FIRST, "--text-file", "-", "--cite-file", "-"],
            2,
            "two options read standard input",
        ),
        (
            vec!["withdraw", FIRST, "--replaced-by", FIRST],
            1,
            "replaced by itself",
        ),
        (
            vec!["tag", "add", "syscall:99999", "--description", "A."],
            1,
            "presence.tsv has no syscall of that number",
        ),
    ];
    let before = checkout.tables();
    for (args, code, message) in cases {
        let out = checkout.run(&args, "");
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(code), "{args:?}: {diagnostic}");
        assert!(diagnostic.contains(message), "{args:?}: {diagnostic}");
        assert!(out.stdout.is_empty(), "{args:?}");
        assert!(checkout.tables() == before, "{args:?}: a table changed");
    }

    let table = checkout.table("fact_tag.tsv");
    fs::write(&table, before[3].replace('\n', "\r\n")).unwrap();
    let broken = checkout.tables();
    for args in [&["check"][..], &["edit", FIRST, "--text", "A."]] {
        let out = checkout.run(args, "");
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        assert!(
            diagnostic.contains("fact_tag.tsv line 1: carriage return"),
            "{args:?}: {diagnostic}"
        );
        assert!(checkout.tables() == broken, "{args:?}: a table changed");
    }
    assert!(!db_path(Path::new(&checkout.0.join("docs/reference"))).exists());
}

#[test]
fn commands_that_run_at_once_all_keep_their_rows() {
    let checkout = Checkout::new();
    let ids: Vec<String> = (0..6).map(|n| format!("{NEW}{n}")).collect();
    let children: Vec<Child> = ids
        .iter()
        .map(|id| {
            checkout.spawn(
                &[
                    "add",
                    id,
                    "--text",
                    "A read.",
                    "--evidence",
                    "disasm",
                    "--stated",
                ],
                "",
            )
        })
        .collect();
    for child in children {
        let out = child.wait_with_output().unwrap();
        let diagnostic = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(0), "{diagnostic}");
    }
    let [_, fact, ..] = checkout.tables();
    let landed: Vec<&str> = fact
        .lines()
        .filter_map(|line| line.split('\t').next())
        .filter(|id| id.starts_with(NEW))
        .collect();
    assert_eq!(landed, ids);
}
