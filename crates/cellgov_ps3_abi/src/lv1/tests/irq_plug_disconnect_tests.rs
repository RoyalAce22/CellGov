use super::*;
use crate::lv1::status::{zero_extended, LV1_WRONG_STATE};

#[test]
fn a_free_plug_is_lv1s_wrong_state_with_r5_marked() {
    assert_eq!(
        IRQ_PLUG_FREE_R3 & 0xFFFF_FFFF,
        zero_extended(LV1_WRONG_STATE)
    );
    assert_eq!(IRQ_PLUG_FREE_R3 >> 32, 1 << 2);
}
