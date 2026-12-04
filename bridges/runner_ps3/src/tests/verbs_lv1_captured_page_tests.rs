use super::*;
use crate::captured::LV1_PEEK_SPACES;
use crate::ledger::{LedgerError, LV1_RAM_BOUND, LV1_RAM_BOUND_HEADER};

fn lv1_peek(address: &str) -> [&str; 7] {
    [
        "peek",
        "--space",
        "lv1",
        "--width",
        "8",
        "--address",
        address,
    ]
}

/// Commits an lv1 capture under the bench's workspace root that read the
/// doubleword at 0x689D40.
fn commit_capture(bench: &Bench) {
    let dir = bench
        .scratch
        .join("tests/micro/peeks/lv1_walk/peek/profile");
    std::fs::create_dir_all(&dir).expect("capture dir");
    std::fs::write(
        dir.join("walk.tsv"),
        "address\treads\tagree\tdoubleword\n0x0000000000689d40\t2\tyes\t0x0000000000000000\n",
    )
    .expect("capture");
    std::fs::write(
        bench.scratch.join(LV1_PEEK_SPACES),
        "file\tspace\nlv1_walk/peek/profile/walk.tsv\tlv1\n",
    )
    .expect("spaces");
}

#[test]
fn an_lv1_peek_of_a_captured_page_with_no_recorded_bound_reaches_the_console() {
    let mut bench = Bench::new();
    commit_capture(&bench);
    let result = bench.execute(&lv1_peek("0x689D78"));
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
fn an_lv1_peek_whose_second_page_no_capture_names_is_refused_before_it_waits_or_sends() {
    let mut bench = Bench::new();
    commit_capture(&bench);
    let failure = bench
        .execute(&lv1_peek("0x689D78,0x689E00"))
        .expect_err("refused");
    assert!(
        matches!(
            failure.error,
            RunnerPs3Error::Ledger(LedgerError::NoLv1Bound {
                first: 0x68_9E00,
                last: 0x68_9FFF,
            })
        ),
        "{}",
        failure.error
    );
    assert_eq!(bench.console.calls, Vec::<String>::new());
    assert!(
        !bench.context.queue.dir().exists(),
        "the peek joined the queue"
    );
}

#[test]
fn a_recorded_bound_refuses_a_captured_page_above_its_end_before_it_waits_or_sends() {
    let mut bench = Bench::new();
    commit_capture(&bench);
    std::fs::create_dir_all(bench.scratch.join("tests/micro/ram")).expect("bound source");
    std::fs::write(
        bench.scratch.join(LV1_RAM_BOUND),
        format!("{LV1_RAM_BOUND_HEADER}\n0x600000\ttests/micro/ram\n"),
    )
    .expect("bound");
    let failure = bench.execute(&lv1_peek("0x689D78")).expect_err("refused");
    assert!(
        matches!(
            failure.error,
            RunnerPs3Error::Ledger(LedgerError::OutsideLv1Ram {
                first: 0x68_9C00,
                end: 0x60_0000,
                ..
            })
        ),
        "{}",
        failure.error
    );
    assert_eq!(bench.console.calls, Vec::<String>::new());
}
