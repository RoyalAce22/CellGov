//! CellGov's relative branches against the `ppu_cond_branch_forms`
//! console capture: b and bl, and bc on one CR bit over every pattern of
//! the tested field, in three fields and three hint forms.

use crate::console_cases::assert_branch_probe_matches;

/// [PPC-Book1 p:24 s:2.4] bc with BO2 = 1 leaves CTR alone and branches when `BO0 | (CR[BI] == BO1)` holds.
/// [PPC-Book1 p:21 s:2.4] The "at" hint bits do not change the result.
#[test]
fn each_relative_branch_is_taken_exactly_when_the_console_takes_it_on_both_runs() {
    assert_branch_probe_matches("ppu_cond_branch_forms", 1154);
}
