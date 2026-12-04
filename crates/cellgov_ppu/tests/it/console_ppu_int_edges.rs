//! CellGov's integer instructions against the `ppu_int_edges` console
//! capture, case by case through the differential harness.
//!
//! [PPC-Book1 p:58 s:3.3.8] `divw` leaves RT bits 0:31 undefined, and the LT, GT and EQ bits of CR0 in 64-bit mode.
//! The console leaves bits 0:31 zero and sets CR0 from that 64-bit
//! value, and CellGov does the same, so `divw` and `divwo` replay bit
//! for bit with the other rows.

use crate::console_cases::{assert_probe_matches, capture, table, Capture, Case, Run};

const PROBE: &str = "ppu_int_edges";

/// CR field 0's LT, GT and EQ bits.
const CR0_LT_GT_EQ: u32 = 0xE000_0000;

/// Each case with its index and its two console runs, or `None` when
/// the probe has no capture under the reference profile.
fn rows() -> Option<Vec<(usize, Case, [Run; 2])>> {
    let cases = table(PROBE);
    let console = capture(PROBE, cases.len())?;
    let Capture::Done(runs) = console else {
        panic!("{PROBE}: the run ended inside a case");
    };
    assert_eq!(runs.len(), 1917);
    let rows = cases
        .into_iter()
        .zip(runs)
        .enumerate()
        .map(|(i, (c, r))| (i, c, r))
        .collect();
    Some(rows)
}

fn mnemonic(case: &Case) -> &str {
    case.asm.split([' ', '.']).next().unwrap_or_default()
}

fn is_divw(case: &Case) -> bool {
    matches!(mnemonic(case), "divw" | "divwo")
}

#[test]
fn every_integer_edge_case_matches_the_console() {
    assert_probe_matches(PROBE, 1917);
    let cases = table(PROBE);
    let addc = cases
        .iter()
        .filter(|c| matches!(mnemonic(c), "addc" | "addco"))
        .count();
    let divw = cases.iter().filter(|c| is_divw(c)).count();
    assert_eq!(addc, 98, "the addc and addco rows");
    assert_eq!(divw, 41, "the divw and divwo rows");
}

#[test]
fn the_console_leaves_the_high_word_of_a_divw_quotient_zero() {
    let Some(rows) = rows() else {
        return;
    };
    let mut negative = 0;
    for (_, case, runs) in rows {
        if !is_divw(&case) {
            continue;
        }
        let rt = runs[0].slots[0];
        assert_eq!(rt >> 32, 0, "{}: RT {rt:#018x}", case.id);
        let gt = 0x4000_0000;
        let cr0 = runs[0].cr & CR0_LT_GT_EQ;
        assert_eq!(
            cr0,
            if rt == 0 { 0x2000_0000 } else { gt },
            "{} CR0",
            case.id
        );
        negative += u32::from((rt as u32) >> 31 == 1);
    }
    assert!(negative > 0, "no row had a negative quotient");
}
