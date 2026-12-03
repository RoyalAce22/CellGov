//! CellGov's vector float compares against the `ppu_vfp_compare` console
//! capture: vD and CR in both NJ modes.

use crate::console_cases::{capture, replay, table, varies, Capture};
use cellgov_ppu::differential::CaseOutcome;

const PROBE: &str = "ppu_vfp_compare";

#[test]
fn the_float_compares_and_their_cr6_match_the_console() {
    let cases = table(PROBE);
    let Some(console) = capture(PROBE, cases.len()) else {
        return;
    };
    let Capture::Done(runs) = console else {
        panic!("{PROBE}: the run ended inside a case");
    };
    assert_eq!(runs.len(), 44);
    let mismatches: Vec<String> = cases
        .iter()
        .zip(&runs)
        .enumerate()
        .filter_map(|(index, (case, runs))| {
            let differ = !varies(case, runs).is_empty();
            let outcome = replay(PROBE, case, index, &runs[0]);
            (differ || outcome != CaseOutcome::Pass)
                .then(|| format!("{} [{}]: varies {differ}, {outcome:?}", case.id, case.asm))
        })
        .collect();
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}
