use super::*;
use crate::lv1::status::{zero_extended, LV1_ILLEGAL_PARAMETER_VALUE};

/// [OFW-4.93 lv1 a:0x2EB784-0x2EB794] `li 1; sldi 32; oris 0xffff; ori 0xffef`.
#[test]
fn a_failed_mode_check_returns_illegal_parameter_value_with_r3_marked() {
    assert_eq!(
        PAUSE_MODE_R3,
        (1u64 << 32) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

#[test]
fn the_two_modes_are_the_values_that_equal_their_own_bit_63() {
    let modes = [PAUSE_MODE_DECREMENTER_WAKES, PAUSE_MODE_DECREMENTER_IGNORED];
    assert_eq!(modes, [0, 1]);
    assert!(modes.iter().all(|&mode| mode == mode & 1));
}
