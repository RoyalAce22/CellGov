//! CellGov's VMX instructions against the `ppu_vmx_gap_edges` console
//! capture:
//!
//! - the shift and permute edges;
//! - the Rc = 0 float compares from a seeded CR;
//! - the VSCR after the float operations.

use crate::console_cases::{capture, replay, table, varies, Capture};
use cellgov_ppu::differential::CaseOutcome;

const PROBE: &str = "ppu_vmx_gap_edges";

#[test]
fn the_vmx_gap_edges_match_the_console() {
    let cases = table(PROBE);
    let Some(console) = capture(PROBE, cases.len()) else {
        return;
    };
    let Capture::Done(runs) = console else {
        panic!("{PROBE}: the run ended inside a case");
    };
    assert_eq!(runs.len(), 18);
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
