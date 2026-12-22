use super::*;
use crate::lv1::status::{zero_extended, LV1_NO_ENTRY, LV1_WRONG_STATE};

#[test]
fn each_marked_r3_marks_the_argument_it_names() {
    // [OFW-4.93 lv1 a:0x2E98CC-0x2E98D8] [OFW-4.93 lv1 a:0x2E9A18-0x2E9A28]
    // [OFW-4.93 lv1 a:0x2E9A60-0x2E9A70] [OFW-4.93 lv1 a:0x2E9A2C-0x2E9A3C]
    // The upper word marks the argument register. The lower word holds the LV1 status.
    let marked = |register: u32, status: i64| (1u64 << (32 + register - 3)) | zero_extended(status);
    assert_eq!(END_OF_INTERRUPT_PPE_ID_R3, marked(3, LV1_NO_ENTRY));
    assert_eq!(END_OF_INTERRUPT_THREAD_R3, marked(4, LV1_NO_ENTRY));
    assert_eq!(END_OF_INTERRUPT_PLUG_R3, marked(5, LV1_NO_ENTRY));
    assert_eq!(END_OF_INTERRUPT_WRONG_STATE_R3, marked(5, LV1_WRONG_STATE));
}

/// [OFW-4.93 lv1 a:0x2E9A50-0x2E9A58] `li 0; oris 0xffff; ori 0xfff5`.
#[test]
fn a_plug_with_no_pending_raise_gets_wrong_state_with_no_mark() {
    assert_eq!(
        END_OF_INTERRUPT_NOT_PENDING_R3,
        zero_extended(LV1_WRONG_STATE)
    );
}
