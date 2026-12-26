use super::*;
use crate::lv1::capture_support::peek_field;
use crate::lv1::status::{zero_extended, LV1_BUSY, LV1_NO_ENTRY, LV1_WRONG_STATE};

#[test]
fn a_type_1_spe_does_not_hold_the_state_that_enable_requires() {
    assert_eq!(LOGICAL_SPE_TYPE_1_STATE, 0x0002_0000_0000_0000);
    assert_eq!(ENABLE_LOGICAL_SPE_STATE, 0x0001_0000_0000_0000);
    assert_ne!(LOGICAL_SPE_TYPE_1_STATE, ENABLE_LOGICAL_SPE_STATE);
}

#[test]
fn each_failed_steps_r3_is_its_status_marked_for_its_register() {
    let rows = [
        // [OFW-4.93 lv1 a:0x2FD548-0x2FD554]
        (ENABLE_LOGICAL_SPE_NO_ENTRY_R3, 1, LV1_NO_ENTRY),
        // [OFW-4.93 lv1 a:0x2FBE18-0x2FBE38]
        (ENABLE_LOGICAL_SPE_WRONG_STATE_R3, 1, LV1_WRONG_STATE),
        // [OFW-4.93 lv1 a:0x2FBE94-0x2FBEA4]
        (ENABLE_LOGICAL_SPE_BUSY_R3, 2, LV1_BUSY),
    ];
    for (r3, mark, status) in rows {
        assert_eq!(r3, (mark << 32) | zero_extended(status), "status {status}");
    }
}

#[test]
fn an_enabled_spe_holds_the_active_bit_and_no_busy_bit() {
    assert_eq!(
        LOGICAL_SPE_TYPE_0_ENABLED_FLAGS & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
        CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT
    );
    assert_eq!(LOGICAL_SPE_TYPE_0_ENABLED_FLAGS & SPE_CALL_BUSY_BITS, 0);
}

#[test]
fn an_enabled_spes_status_is_the_value_that_lv1_and_the_kernel_use() {
    // lv1 stores 3 at +3840 of the shadow page [OFW-4.93 lv1 a:0x2F97CC-0x2F97D8],
    // and the kernel waits for 3 there
    // [OFW-4.93 lv2_kernel a:0x8000000000034bc0-0x8000000000034bc4]
    // [OFW-4.93 lv2_kernel a:0x80000000000358e8].
    assert_eq!(LOGICAL_SPE_STATUS_OFFSET, 3840);
    assert_eq!(LOGICAL_SPE_ENABLED_STATUS, 3);
}

#[test]
fn the_4_93_spus_are_the_captured_count_of_the_kernels_enable_loop() {
    // The word at +0 of the kernel's array is `bi.spun`, which bounds its
    // loop [OFW-4.93 lv2_kernel a:0x8000000000038794-0x80000000000387c8].
    let handler = enable_logical_spe_handler("4.93").expect("the 4.93 handler");
    let counts = peek_field(LOGICAL_SPE_TYPE_0_CAPTURE, "type_0_objects.tsv", "counts");
    assert_eq!(handler.spus, counts >> 32);
}
