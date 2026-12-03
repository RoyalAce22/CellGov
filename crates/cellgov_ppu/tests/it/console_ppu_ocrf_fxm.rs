//! CellGov's `mtocrf` and `mfocrf` against the `ppu_ocrf_fxm` console
//! capture: `mtocrf` with several FXM bits writes the leftmost field only,
//! and `mfocrf` reads the whole CR for one-hot and multi-bit FXMs.

use crate::console_cases::{capture, replay, table, varies, Capture};
use cellgov_ppu::differential::CaseOutcome;

const PROBE: &str = "ppu_ocrf_fxm";

#[test]
fn ocrf_moves_with_any_fxm_match_the_console() {
    let cases = table(PROBE);
    let Some(console) = capture(PROBE, cases.len()) else {
        return;
    };
    let Capture::Done(runs) = console else {
        panic!("{PROBE}: the run ended inside a case");
    };
    assert_eq!(runs.len(), 11);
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
