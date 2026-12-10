//! CellGov's branches against the `ppu_branch_keeps_fpr_vr` console
//! capture: a taken b, bc, bdnz, bl, bcl, bctr, bctrl or blr keeps the
//! FPRs, the VRs and the FPSCR.

use crate::console_cases::assert_branch_probe_matches;

/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn each_taken_branch_form_keeps_the_fprs_the_vrs_and_the_fpscr_as_the_console_does() {
    assert_branch_probe_matches("ppu_branch_keeps_fpr_vr", 9);
}
