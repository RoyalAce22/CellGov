use super::peek_support::{assert_reaches_console, assert_refused_before_console, lv1_peek};
use super::*;
use crate::ledger::{LedgerError, LV1_RAM_BOUND, LV1_RAM_BOUND_HEADER};

/// Records lv1 RAM as ending at 0x10000000, from a capture directory
/// under the bench's workspace root.
fn record_bound(bench: &Bench) {
    std::fs::create_dir_all(bench.scratch.join("tests/micro/ram")).expect("capture dir");
    std::fs::write(
        bench.scratch.join(LV1_RAM_BOUND),
        format!("{LV1_RAM_BOUND_HEADER}\n0x10000000\ttests/micro/ram\n"),
    )
    .expect("bound");
}

#[test]
fn an_lv1_peek_with_no_recorded_bound_is_refused_before_it_waits_or_sends() {
    let mut bench = Bench::new();
    let failure = assert_refused_before_console(&mut bench, &lv1_peek("0x374000"), |error| {
        matches!(
            error,
            LedgerError::NoLv1Bound {
                first: 0x37_4000,
                ..
            }
        )
    });
    assert_eq!(failure.error.exit_code(), ExitCode::Refused);
}

#[test]
fn an_lv1_peek_at_the_recorded_end_of_ram_is_refused_before_it_waits_or_sends() {
    let mut bench = Bench::new();
    record_bound(&bench);
    assert_refused_before_console(&mut bench, &lv1_peek("0x10000000"), |error| {
        matches!(
            error,
            LedgerError::OutsideLv1Ram {
                end: 0x1000_0000,
                ..
            }
        )
    });
}

#[test]
fn an_lv1_peek_whose_later_page_lies_above_the_end_of_ram_is_refused_before_it_waits_or_sends() {
    let mut bench = Bench::new();
    record_bound(&bench);
    assert_refused_before_console(&mut bench, &lv1_peek("0x374000,0x10000000"), |error| {
        matches!(
            error,
            LedgerError::OutsideLv1Ram {
                first: 0x1000_0000,
                end: 0x1000_0000,
                ..
            }
        )
    });
}

#[test]
fn an_lv2_peek_is_not_refused_for_want_of_a_recorded_lv1_bound() {
    let mut bench = Bench::new();
    assert_reaches_console(
        &mut bench,
        &["peek", "--space", "lv2", "--width", "8", "--address", "0x0"],
    );
}

#[test]
fn an_lv1_peek_inside_the_recorded_ram_reaches_the_console() {
    let mut bench = Bench::new();
    record_bound(&bench);
    assert_reaches_console(&mut bench, &lv1_peek("0x374000"));
}

#[test]
fn an_lv1_peek_of_the_last_page_below_the_recorded_end_of_ram_reaches_the_console() {
    let mut bench = Bench::new();
    record_bound(&bench);
    assert_reaches_console(&mut bench, &lv1_peek("0xFFFFE00"));
}
