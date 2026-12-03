//! CellGov's `divw` against the `ppu_divw_quotient` console capture: the
//! quotient's high word stays zero for every sign class, and CR0 compares
//! the zero-extended quotient.

use crate::console_cases::{capture, replay, table, varies, Capture};
use cellgov_ppu::differential::CaseOutcome;

const PROBE: &str = "ppu_divw_quotient";

#[test]
fn divw_over_the_sign_classes_matches_the_console() {
    let cases = table(PROBE);
    let Some(console) = capture(PROBE, cases.len()) else {
        return;
    };
    let Capture::Done(runs) = console else {
        panic!("{PROBE}: the run ended inside a case");
    };
    assert_eq!(runs.len(), 6);
    for (index, (case, runs)) in cases.iter().zip(&runs).enumerate() {
        assert!(
            varies(case, runs).is_empty(),
            "{}: the runs differ",
            case.id
        );
        assert_eq!(
            replay(PROBE, case, index, &runs[0]),
            CaseOutcome::Pass,
            "{} [{}]",
            case.id,
            case.asm
        );
    }
}
