//! Two valid SLB entries of an MFC for one segment.

use super::*;

#[test]
fn the_lower_index_wins_when_two_slb_entries_hold_the_segment() {
    // [CBE-Handbook p:105 s:4.3.3.3] The SLB does not detect several entries that match, and the result is unpredictable. CellGov takes the lower index.
    let mapped = registers(0, false);
    let memory = memory(2, 0x5000 | RW | R, 0);
    let ea = SEGMENT + 0x2010;
    let not_found = MfcTranslationError::NotFound { ea };
    // `registers` puts the entry that leads to the page at index 5.
    for (index, expected) in [(4, Err(not_found)), (6, Ok(0x5000))] {
        let mut registers = mapped;
        registers.slb[index] = MfcSlbEntry {
            esid: SEGMENT | SLB_VALID,
            vsid: (VSID + 1) << 12,
        };
        let given = translate_mfc_address(&registers, &memory, ea, MfcAccess::Get);
        assert_eq!(given.map(|page| page.ra), expected, "the entry at {index}");
    }
}
