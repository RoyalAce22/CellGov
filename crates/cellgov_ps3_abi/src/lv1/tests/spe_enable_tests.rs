use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY};

#[test]
fn a_type_1_spe_does_not_hold_the_state_that_enable_requires() {
    assert_eq!(LOGICAL_SPE_TYPE_1_STATE, 0x0002_0000_0000_0000);
    assert_eq!(ENABLE_LOGICAL_SPE_STATE, 0x0001_0000_0000_0000);
    assert_ne!(LOGICAL_SPE_TYPE_1_STATE, ENABLE_LOGICAL_SPE_STATE);
}

/// lv1 builds the r3 from 1 shifted left by 32, with the low word of
/// `LV1_NO_ENTRY` [OFW-4.93 lv1 a:0x2FD548-0x2FD554].
#[test]
fn the_failed_step_r3_is_no_entry_marked_for_r3() {
    assert_eq!(
        ENABLE_LOGICAL_SPE_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
}
