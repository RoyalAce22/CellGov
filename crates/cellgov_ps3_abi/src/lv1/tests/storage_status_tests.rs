use super::*;

/// [OFW-4.93 lv1 a:0x251F58] `li r0, -6`; [OFW-4.93 lv1 a:0x251F28]
/// `li r0, -11`; [OFW-4.93 lv1 a:0x25600C] `li r3, -6`.
#[test]
fn the_status_core_and_method_statuses_keep_their_linux_values() {
    assert_eq!(ASYNC_STATUS_NO_DEVICE_STATUS, -6);
    assert_eq!(ASYNC_STATUS_NOT_READY_STATUS, -11);
    assert_eq!(ASYNC_STATUS_NONE_STATUS, -6);
}

#[test]
fn the_slot_word_flag_is_the_sign_bit_alone() {
    // [OFW-4.93 lv1 a:0x256060-0x256068] `ld r0, 2616(r31); cmpdi; bge`.
    // The status method reaches the slot word only when the open's `r5` is negative.
    assert_eq!(ASYNC_STATUS_SLOT_WORD_FLAG.count_ones(), 1);
    assert!((ASYNC_STATUS_SLOT_WORD_FLAG as i64) < 0);
    assert!((!ASYNC_STATUS_SLOT_WORD_FLAG as i64) >= 0);
}
