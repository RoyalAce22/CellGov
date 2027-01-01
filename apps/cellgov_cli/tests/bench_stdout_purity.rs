//! The renderer never changes what stdout says.
//!
//! The bar run must reach the expected stderr lines before comparison.
//! The boot uses the reference cell's cap and selection.
//!
//! Needs an installed title: the contract is about a real boot's
//! output, and no synthetic input reaches the step loop.

#![allow(
    clippy::print_stderr,
    reason = "integration test: named pending and not-installed skips are its only output channel"
)]

use std::process::Command;

use cellgov_compare::witnesses::TITLE_NOT_INSTALLED_SENTINEL;
use cellgov_compare::BootSummary;
use cellgov_testkit::scratch::scratch_labeled;
use registry::{boot_anchor_path, titles, workspace_root, TitleUnderTest};

#[path = "common/boot_log_messages.rs"]
mod boot_log_messages;
use boot_log_messages::{messages, run_folders, take_end, take_guest_lines};

#[path = "common/registry.rs"]
mod registry;

#[path = "common/title_suite_checks.rs"]
mod title_suite_checks;
use title_suite_checks::by_cost_from;

struct Run {
    stdout: String,
    stderr: String,
}

/// Run `cellgov` with `args`, or `None` when the title is not
/// installed on this machine.
fn run(args: &[&str]) -> Option<Run> {
    let out = Command::new(env!("CARGO_BIN_EXE_cellgov"))
        .args(args)
        // The log writes an absolute VFS root in another form than the terminal.
        // The default root is relative, so both spell each path alike.
        .env_remove("CELLGOV_PS3_VFS_ROOT")
        .current_dir(workspace_root())
        .output()
        .expect("spawn cellgov");
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    if stderr.contains(TITLE_NOT_INSTALLED_SENTINEL) {
        return None;
    }
    Some(Run {
        stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
        stderr,
    })
}

fn tail(text: &str) -> String {
    text.lines().rev().take(12).collect::<Vec<_>>().join("\n")
}

fn assert_rendered(run: &Run, tag: &str, what: &str) {
    assert!(
        run.stderr.contains(&format!("[{tag}]")),
        "{what}: no [{tag}] threshold line reached stderr, so the comparison would \
         not have exercised the renderer. stderr tail:\n{}",
        tail(&run.stderr)
    );
}

fn assert_not_rendered(run: &Run, tag: &str, what: &str) {
    assert!(
        !run.stderr.contains(&format!("[{tag}]")),
        "{what}: --no-progress still rendered a [{tag}] line"
    );
}

/// A boot can emit progress before it fails. Require a result line
/// before comparing stdout.
fn assert_result_stream(run: &Run, needle: &str, what: &str) {
    assert!(
        run.stdout.contains(needle),
        "{what}: stdout carries no {needle:?} line, so there was no result stream to \
         compare. stdout tail:\n{}",
        tail(&run.stdout)
    );
}

/// Registered runnable titles, cheapest recorded trajectory first.
///
/// `registry_structure` requires each runnable title to have a
/// committed baseline. An unreadable or malformed baseline is a
/// input defect.
fn by_cost() -> Vec<(u64, TitleUnderTest)> {
    by_cost_from(titles(), |title| {
        let path = boot_anchor_path(&title.content_id, &title.reference);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{}: read {}: {e}", title.short_name, path.display()));
        let summary: BootSummary = serde_json::from_str(&text).unwrap_or_else(|e| {
            panic!(
                "{}: {} is not a BootSummary: {e}",
                title.short_name,
                path.display()
            )
        });
        summary.steps
    })
}

/// The first installed title's rendering run, with the argv that
/// produced it and the cap it used.
struct Baseline {
    args: Vec<String>,
    run: Run,
}

/// Run `build(title, cap)` against each title cheapest-first and keep
/// the first that is installed.
///
/// The successful invocation is the case's own rendering run, so
/// finding the title costs no extra boot.
fn first_installed(build: impl Fn(&str, &str) -> Vec<String>) -> Baseline {
    for (_, title) in by_cost() {
        // The reference cell's own cap. It bounds module_start too, so
        // a run under a smaller cap dies before the step loop.
        let cap = title.max_steps.to_string();
        let mut args = build(&title.short_name, &cap);
        // An unflagged selection refuses when the store holds several
        // firmwares or several game versions, so the boot names the
        // cell.
        args.push("--fw".to_string());
        args.push(title.reference.fw.clone());
        // A firmware-shipped title has no game-version axis, and the
        // composition refuses the flag for one.
        if let Some(v) = &title.reference.game_ver {
            args.push("--game-ver".to_string());
            args.push(v.clone());
        }
        let borrowed: Vec<&str> = args.iter().map(String::as_str).collect();
        match run(&borrowed) {
            Some(run) => return Baseline { args, run },
            None => eprintln!("SKIP not installed: {}", title.short_name),
        }
    }
    panic!("no title in the registry is installed; the purity gate did not run");
}

fn again_with(baseline: &Baseline, extra: &str) -> Run {
    let mut args: Vec<&str> = baseline.args.iter().map(String::as_str).collect();
    args.push(extra);
    run(&args).expect("the first invocation found this title installed")
}

/// Whether `tok` is a `Duration` the boot printed: digits, then a time
/// unit. Every boot stamps one on each module_start line, so both
/// cases below need the blanking, not just `boot run`.
fn is_duration(tok: &str) -> bool {
    let digits = tok.trim_end_matches(|c: char| !c.is_ascii_digit() && c != '.');
    let unit = &tok[digits.len()..];
    !digits.is_empty()
        && digits.chars().all(|c| c.is_ascii_digit() || c == '.')
        // Duration's own Debug spellings. The micro sign is escaped so
        // this file stays ASCII.
        && matches!(unit, "s" | "ms" | "ns" | "us" | "\u{b5}s")
}

/// `tok` with a wall-time measurement replaced by a fixed stand-in.
fn blank_token(tok: &str) -> String {
    for field in ["wall_ns=", "steps_per_sec="] {
        if tok.starts_with(field) {
            return format!("{field}<measured>");
        }
    }
    if is_duration(tok) {
        return "<measured>".to_string();
    }
    tok.to_string()
}

/// Masks wall time in the result stream.
///
/// Keep line breaks so a stray newline still changes the comparison.
fn blank_measurements(stdout: &str) -> String {
    stdout
        .lines()
        .map(|line| {
            line.split_whitespace()
                .map(blank_token)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn the_bench_bar_never_changes_what_stdout_says() {
    let with_bar = first_installed(|title, cap| {
        vec![
            "boot".into(),
            "bench-once".into(),
            "--title".into(),
            title.into(),
            "--max-steps".into(),
            cap.into(),
        ]
    });
    let without_bar = again_with(&with_bar, "--no-progress");

    assert_rendered(&with_bar.run, "bench", "boot bench-once");
    assert_not_rendered(&without_bar, "bench", "boot bench-once");
    assert_result_stream(
        &with_bar.run,
        "BENCH_RESULT ",
        "boot bench-once with the bar",
    );
    assert_result_stream(
        &without_bar,
        "BENCH_RESULT ",
        "boot bench-once --no-progress",
    );
    assert_eq!(
        blank_measurements(&with_bar.run.stdout),
        blank_measurements(&without_bar.stdout),
        "the bar moved boot bench-once's result stream"
    );
    assert!(
        !with_bar.run.stdout.contains("[bench]"),
        "a threshold line landed on the result stream"
    );
}

#[test]
fn the_boot_run_bar_never_changes_what_stdout_says() {
    let scratch = scratch_labeled("bench_stdout_purity");
    let log = scratch.join("log");
    let with_bar = first_installed(|title, cap| {
        vec![
            "boot".into(),
            "run".into(),
            "--log-dir".into(),
            log.to_str().expect("a UTF-8 scratch path").into(),
            "--title".into(),
            title.into(),
            "--max-steps".into(),
            cap.into(),
        ]
    });
    let without_bar = again_with(&with_bar, "--no-progress");

    assert_rendered(&with_bar.run, "boot", "boot run");
    assert_not_rendered(&without_bar, "boot", "boot run");
    assert_result_stream(&with_bar.run, "outcome: ", "boot run with the bar");
    assert_result_stream(&without_bar, "outcome: ", "boot run --no-progress");
    assert_eq!(
        blank_measurements(&with_bar.run.stdout),
        blank_measurements(&without_bar.stdout),
        "the bar moved boot run's result stream"
    );
    assert!(
        !with_bar.run.stdout.contains("[boot]"),
        "a threshold line landed on the result stream"
    );

    // Two equal boots have equal logs apart from the head, also with a bar in one
    // of them, whose lines have a host time. The terminal has each line of the
    // log.
    let runs = run_folders(&log);
    let [first, second] = &runs[..] else {
        panic!("two runs: {runs:?}");
    };
    let read = |run: &std::path::Path, name| {
        std::fs::read(run.join(name)).unwrap_or_else(|e| panic!("read {name}: {e}"))
    };
    for name in ["kernel.tty", "game.tty"] {
        assert!(read(first, name) == read(second, name), "{name}");
    }
    for name in ["cellgov.log", "timeline.log"] {
        let of_run = |run| String::from_utf8_lossy(&read(run, name)).into_owned();
        let report = of_run(first);
        // The records with their steps, which `messages` leaves out.
        let records = |report: &str| -> String {
            let (_, records) = report.split_once("\n---\n").expect("the end of the head");
            records.to_string()
        };
        assert_eq!(records(&report), records(&of_run(second)), "{name}");
        let mut messages = messages(&report);
        take_guest_lines(&mut messages);
        take_end(&mut messages);
        // A log with no message would pass the comparison below.
        let has_outcome = messages
            .iter()
            .any(|(_, text)| text.lines().any(|line| line.starts_with("outcome: ")));
        assert!(has_outcome, "{name}: {report}");
        // Only the log has the stages.
        messages.retain(|(_, text)| !text.starts_with("stage: "));
        let logged = messages.iter().flat_map(|(_, text)| text.lines());
        for line in logged.filter(|line| !line.is_empty()) {
            let streams = [&with_bar.run.stdout, &with_bar.run.stderr];
            let is_printed = streams.iter().any(|text| text.lines().any(|l| l == line));
            assert!(is_printed, "{name}: {line}");
        }
    }
}
