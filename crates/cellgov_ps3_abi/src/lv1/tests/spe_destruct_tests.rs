use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

#[test]
fn the_failed_step_r3_is_no_entry_marked_for_r3() {
    // lv1 sets bit 32 and places `LV1_NO_ENTRY` in the low word of `r3`
    // [OFW-4.93 lv1 a:0x2FD7C4-0x2FD7E8].
    assert_eq!(
        DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}

#[test]
fn the_busy_bit_is_the_one_the_helper_tests() {
    // The helper tests bit 36, counted from the low end, of the doubleword at
    // offset 184 [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58].
    assert_eq!(DESTRUCT_LOGICAL_SPE_BUSY_BIT, 1 << 36);
}
