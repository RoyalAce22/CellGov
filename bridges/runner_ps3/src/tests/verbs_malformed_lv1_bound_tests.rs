use super::*;
use crate::ledger::{LedgerError, LV1_RAM_BOUND, LV1_RAM_BOUND_HEADER};

/// Writes a bound record whose end is not hex, so it does not parse.
fn record_malformed_bound(bench: &Bench) {
    std::fs::create_dir_all(bench.scratch.join("tests/micro/ram")).expect("capture dir");
    std::fs::write(
        bench.scratch.join(LV1_RAM_BOUND),
        format!("{LV1_RAM_BOUND_HEADER}\n256MB\ttests/micro/ram\n"),
    )
    .expect("bound");
}

#[test]
fn an_lv2_peek_reaches_the_console_while_the_lv1_bound_record_is_malformed() {
    let mut bench = Bench::new();
    record_malformed_bound(&bench);
    let words = ["peek", "--space", "lv2", "--width", "8", "--address", "0x0"];
    let result = bench.execute(&words);
    if let Err(failure) = &result {
        assert!(
            !matches!(failure.error, RunnerPs3Error::Ledger(_)),
            "{}",
            failure.error
        );
    }
    assert!(
        !bench.console.calls.is_empty(),
        "the peek never reached the console"
    );
}

#[test]
fn an_lv1_peek_is_refused_as_usage_before_it_waits_or_sends_while_the_bound_record_is_malformed() {
    let mut bench = Bench::new();
    record_malformed_bound(&bench);
    let words = [
        "peek",
        "--space",
        "lv1",
        "--width",
        "8",
        "--address",
        "0x374000",
    ];
    let failure = bench.execute(&words).expect_err("refused");
    assert!(
        matches!(
            failure.error,
            RunnerPs3Error::Ledger(LedgerError::Malformed {
                file: LV1_RAM_BOUND,
                line: 2,
                ..
            })
        ),
        "{}",
        failure.error
    );
    assert_eq!(failure.error.exit_code(), ExitCode::Usage);
    assert_eq!(bench.console.calls, Vec::<String>::new());
    assert!(
        !bench.context.queue.dir().exists(),
        "the peek joined the queue"
    );
}
