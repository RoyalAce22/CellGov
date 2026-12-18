//! The `--save-tally` write of a `boot bench --all` sweep over a store
//! that holds none of the registry's declared cells. Self-contained:
//! the store is an empty scratch directory, so every cell is not
//! installed or pending and no boot runs.

use std::path::Path;
use std::process::Command;

use cellgov_testkit::paths::workspace_root;
use cellgov_testkit::scratch::scratch_labeled;

/// The tally words a sweep that booted nothing can count.
const NOTHING_RAN_WORDS: [&str; 2] = ["not installed", "pending"];

/// `boot bench --all --runs 1 --save-tally TALLY` over the empty store
/// at `store`: `(exit code, stdout, stderr)`.
fn sweep(store: &Path, tally: &Path) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .arg("--vfs-root")
        .arg(store)
        .args(["--no-color", "--no-progress", "--no-input"])
        .args(["boot", "bench", "--all", "--runs", "1", "--save-tally"])
        .arg(tally)
        // The operator's exported variables stay out of the sweep. The
        // flag above already outranks an exported root. An exported
        // CELLGOV_NO_FIRMWARE_DIR reaches every cell's composition and
        // ends the sweep with a store error, ahead of its tally.
        .env_remove("CELLGOV_PS3_VFS_ROOT")
        .env_remove("CELLGOV_NO_FIRMWARE_DIR")
        .current_dir(workspace_root())
        .output()
        .expect("spawn cellgov boot bench --all");
    (
        out.status.code().expect("the process was not signalled"),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// The `(count, word)` rows of a tally file, after its header.
fn tally_rows(tsv: &str) -> Vec<(usize, String)> {
    let mut lines = tsv.lines();
    assert_eq!(lines.next(), Some("cells\tverdict"), "tally header:\n{tsv}");
    lines
        .map(|line| {
            let (n, word) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("tally row {line:?} has no tab:\n{tsv}"));
            let n = n
                .parse()
                .unwrap_or_else(|e| panic!("tally row {line:?}: count {n:?}: {e}"));
            (n, word.to_string())
        })
        .collect()
}

#[test]
fn a_sweep_that_ran_no_cell_writes_its_tally_before_it_refuses() {
    let root = scratch_labeled("bench-all-tally-written");
    let store = root.join("dev_hdd0");
    std::fs::create_dir_all(&store).expect("create the empty store");
    let tally = root.join("tally.tsv");

    let (code, stdout, stderr) = sweep(&store, &tally);

    assert_eq!(code, 1, "the nothing-ran refusal exits 1:\n{stderr}");
    let written = std::fs::read_to_string(&tally).unwrap_or_else(|e| {
        panic!(
            "the refused sweep left no tally at {}: {e}\nstderr:\n{stderr}",
            tally.display()
        )
    });
    let rows = tally_rows(&written);
    assert!(!rows.is_empty(), "the tally counts no verdict:\n{written}");
    for (_, word) in &rows {
        assert!(
            NOTHING_RAN_WORDS.contains(&word.as_str()),
            "an empty store gave a {word:?} row:\n{written}"
        );
    }
    let count_of = |word: &str| rows.iter().find(|(_, w)| w == word).map_or(0, |(n, _)| *n);
    let total: usize = rows.iter().map(|(n, _)| n).sum();
    let parts: Vec<String> = rows.iter().map(|(n, w)| format!("{n} {w}")).collect();
    let tally_line = format!(
        "boot bench --all: {total} declared cell(s): {}",
        parts.join(", ")
    );
    assert_eq!(
        stdout.lines().last(),
        Some(tally_line.as_str()),
        "the file and the printed tally line disagree:\n{stdout}"
    );
    let refusal = format!(
        "boot bench --all: none of the {total} declared cell(s) ran ({} not installed, {} \
         pending); nothing gated",
        count_of("not installed"),
        count_of("pending"),
    );
    assert_eq!(
        stderr.lines().collect::<Vec<_>>(),
        [refusal.as_str()],
        "the sweep's stderr is its nothing-ran refusal alone"
    );
}

#[test]
fn a_tally_write_that_fails_ends_the_sweep_with_a_named_failure_ahead_of_the_refusal() {
    let root = scratch_labeled("bench-all-tally-unwritable");
    let store = root.join("dev_hdd0");
    std::fs::create_dir_all(&store).expect("create the empty store");
    // No directory of that name exists, so the write fails on every
    // host.
    let tally = root.join("missing").join("tally.tsv");

    let (code, _, stderr) = sweep(&store, &tally);

    assert_eq!(code, 1, "a failed tally write exits 1:\n{stderr}");
    let named = format!(
        "boot bench --all: cannot write the tally to {}: ",
        tally.display()
    );
    let lines: Vec<&str> = stderr.lines().collect();
    assert_eq!(
        lines.len(),
        1,
        "the write failure is the sweep's one stderr line, with no refusal after it:\n{stderr}"
    );
    assert!(
        lines[0].starts_with(&named),
        "stderr {:?} does not name the failed write {named:?}",
        lines[0]
    );
    assert!(
        !tally.exists(),
        "the sweep reported a failed write and wrote"
    );
}
