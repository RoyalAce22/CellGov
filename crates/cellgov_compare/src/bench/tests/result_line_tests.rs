use std::time::Duration;

use cellgov_time::Budget;

use super::*;

fn parse(stdout: &str) -> Result<BenchBootResult, ParseBenchError> {
    parse_bench_result(stdout).map(|p| p.result)
}

#[test]
fn parse_bench_result_round_trips_every_boot_outcome() {
    let variants = [
        BootOutcome::ProcessExit,
        BootOutcome::Fault,
        BootOutcome::MaxSteps,
        BootOutcome::RsxWriteCheckpoint,
        BootOutcome::PcReached(0x10381ce8),
        BootOutcome::TimeOverflow,
    ];
    for v in variants {
        let line = format!(
            "BENCH_RESULT run_index=0 steps=1 wall_ns=1 steps_per_sec=1000000000 budget=256 outcome={v}\n"
        );
        let r = parse(&line).unwrap_or_else(|e| panic!("round-trip parse failed for {v:?}: {e}"));
        assert_eq!(r.outcome, v, "round-trip mismatch for {v:?}");
    }
}

#[test]
fn parse_bench_result_extracts_fields() {
    let stdout = "some preamble\nBENCH_RESULT run_index=2 steps=1402388 wall_ns=323000000 steps_per_sec=4341759 budget=256 outcome=ProcessExit\ntrailing noise\n";
    let parsed = parse_bench_result(stdout).expect("parses");
    assert!(parsed.warnings.is_empty(), "got {:?}", parsed.warnings);
    let r = parsed.result;
    assert_eq!(r.run_index, 2);
    assert_eq!(r.steps, 1402388);
    assert_eq!(r.wall.as_millis(), 323);
    assert_eq!(r.budget, Budget::new(256));
    assert_eq!(r.outcome, BootOutcome::ProcessExit);
}

#[test]
fn the_result_line_round_trips_every_field() {
    for index in [0usize, 1, 7] {
        for ns in [
            1u64,
            400,
            750,
            999_999,
            1_000_001,
            1_234_567_891,
            3_037_000_123,
        ] {
            let r = BenchBootResult {
                run_index: index,
                steps: 12345,
                wall: Duration::from_nanos(ns),
                budget: Budget::new(256),
                outcome: BootOutcome::MaxSteps,
            };
            let parsed =
                parse_bench_result(&format!("{}\n", format_bench_result(&r))).expect("parses");
            assert_eq!(parsed.result, r, "run_index={index} wall_ns={ns}");
            assert!(parsed.warnings.is_empty(), "got {:?}", parsed.warnings);
        }
    }
}

#[test]
fn the_printed_steps_per_sec_is_the_rounded_quotient() {
    let r = BenchBootResult {
        run_index: 0,
        steps: 390_435,
        wall: Duration::from_nanos(3_038_513_400),
        budget: Budget::new(256),
        outcome: BootOutcome::MaxSteps,
    };
    // 390435 / 3.0385134 s = 128495.40...
    assert_eq!(r.steps_per_sec(), 128_495);
    assert!(format_bench_result(&r).contains(" steps_per_sec=128495 "));
    // Half a unit rounds up: 3 steps in 2 s is 1.5 per second.
    let half = BenchBootResult {
        steps: 3,
        wall: Duration::from_secs(2),
        ..r
    };
    assert_eq!(half.steps_per_sec(), 2);
}

#[test]
fn a_zero_wall_reports_a_zero_rate() {
    let r = BenchBootResult {
        run_index: 0,
        steps: 5,
        wall: Duration::ZERO,
        budget: Budget::new(256),
        outcome: BootOutcome::MaxSteps,
    };
    assert_eq!(r.steps_per_sec(), 0);
}

/// The `key=value` fields of a well-formed result line, in emitter order.
const LINE_FIELDS: &[(&str, &str)] = &[
    ("run_index", "0"),
    ("steps", "1"),
    ("wall_ns", "1"),
    ("steps_per_sec", "1"),
    ("budget", "256"),
    ("outcome", "ProcessExit"),
];

/// Renders a result line from `LINE_FIELDS`, with `key` dropped when
/// `value` is `None` and set to the value otherwise.
fn line(key: &str, value: Option<&str>) -> String {
    assert!(
        LINE_FIELDS.iter().any(|(k, _)| *k == key),
        "no result-line field {key:?}"
    );
    let mut out = String::from("BENCH_RESULT");
    for (k, v) in LINE_FIELDS {
        let v = if *k == key { value } else { Some(*v) };
        if let Some(v) = v {
            out.push_str(&format!(" {k}={v}"));
        }
    }
    out.push('\n');
    out
}

fn line_without(key: &str) -> String {
    line(key, None)
}

fn line_with(key: &str, value: &str) -> String {
    line(key, Some(value))
}

/// Each row is a case name, a stdout and the error the parse returns.
fn parse_error_cases() -> Vec<(String, String, ParseBenchError)> {
    use ParseBenchError as E;
    let missing = [
        ("run_index", E::MissingRunIndex),
        ("steps", E::MissingSteps),
        ("wall_ns", E::MissingWallNs),
        ("budget", E::MissingBudget),
        ("outcome", E::MissingOutcome),
    ];
    type Variant = fn(String) -> E;
    let malformed: [(&str, &str, Variant); 5] = [
        ("run_index", "last", E::MalformedRunIndex),
        ("steps", "abc", E::MalformedSteps),
        ("wall_ns", "xyz", E::MalformedWallNs),
        // A wall beyond u64 nanoseconds is malformed, not clamped.
        ("wall_ns", "99999999999999999999999", E::MalformedWallNs),
        ("budget", "lots", E::MalformedBudget),
    ];
    let mut cases: Vec<_> = missing
        .into_iter()
        .map(|(key, want)| (format!("missing {key}"), line_without(key), want))
        .collect();
    cases.extend(malformed.into_iter().map(|(key, value, want)| {
        let name = format!("malformed {key}={value}");
        (name, line_with(key, value), want(value.to_string()))
    }));
    let full = line_with("run_index", "0");
    cases.extend([
        (
            "no result line".to_string(),
            "just some noise\nbut no result line\n".to_string(),
            E::NoResultLine,
        ),
        // The prefix is a whole token: a line that only starts with the
        // same letters is not a result line.
        (
            "longer token sharing the prefix".to_string(),
            full.replacen("BENCH_RESULT", "BENCH_RESULTS", 1),
            E::NoResultLine,
        ),
        (
            "duplicate result line".to_string(),
            format!("{full}{}", line_with("run_index", "1")),
            E::DuplicateResultLine,
        ),
    ]);
    cases
}

#[test]
fn parse_bench_result_refuses_each_malformed_line() {
    let cases = parse_error_cases();
    assert_eq!(cases.len(), 13);
    let mismatches: Vec<String> = cases
        .iter()
        .filter_map(|(name, stdout, want)| {
            let got = parse(stdout);
            (got.as_ref().err() != Some(want))
                .then(|| format!("case {name}: {stdout:?}: expected Err({want:?}), got {got:?}"))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{} of {} rows failed:\n{}",
        mismatches.len(),
        cases.len(),
        mismatches.join("\n")
    );
}

#[test]
fn parse_bench_result_errors_on_unknown_outcome() {
    let stdout =
        "BENCH_RESULT run_index=0 steps=1 wall_ns=1 steps_per_sec=1 budget=256 outcome=WhoKnows\n";
    match parse(stdout).unwrap_err() {
        ParseBenchError::UnparseableOutcome { token, source: _ } => {
            assert_eq!(token, "WhoKnows");
        }
        other => panic!("expected UnparseableOutcome, got {other:?}"),
    }
}

/// A skipped token is data the caller renders, never a print from
/// inside the reader.
#[test]
fn a_skipped_token_comes_back_as_a_warning() {
    let stdout = "BENCH_RESULT run_index=0 steps=1 wall_ns=1 steps_per_sec=fast budget=256 outcome=ProcessExit shiny=yes\n";
    let parsed =
        parse_bench_result(stdout).expect("a redundant or unknown token does not reject the line");
    assert_eq!(
        parsed.warnings,
        vec![
            BenchLineWarning::MalformedStepsPerSec("fast".to_string()),
            BenchLineWarning::UnknownToken("shiny=yes".to_string()),
        ]
    );
    assert!(parsed.warnings[1].to_string().contains("shiny=yes"));
}
