use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

/// lv1 builds the r3 from 1 shifted left by 32, with the low word of
/// `LV1_NO_ENTRY` [OFW-4.93 lv1 a:0x2FD7C4-0x2FD7E8].
#[test]
fn the_failed_step_r3_is_no_entry_marked_for_r3() {
    assert_eq!(
        DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}

/// The helper tests the doubleword at +184 shifted left by 27, under a
/// mask of one bit [OFW-4.93 lv1 a:0x2F9B48-0x2F9B58]: bit 36 counted
/// from the low end.
#[test]
fn the_busy_bit_is_the_one_the_helper_tests() {
    assert_eq!(DESTRUCT_LOGICAL_SPE_BUSY_BIT, 1 << 36);
}
