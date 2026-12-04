use super::*;
use crate::lv1::status::{LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

/// The method builds the status as 2 << 32, then `oris` 0xFFFF and `ori`
/// 0xFFEF [OFW-4.93 lv1 a:0x2FA4FC-0x2FA528].
#[test]
fn the_mask_refusal_is_minus_17_with_bit_1_of_the_high_word_set() {
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_MASK_R3,
        (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

/// Each class failure builds the status as its mark << 32, then `oris`
/// 0xFFFF and `ori` 0xFFFA: mark 1 for r3
/// [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0] and mark 4 for r5
/// [OFW-4.93 lv1 a:0x2FCD78-0x2FCD84].
#[test]
fn the_class_failures_are_minus_6_marked_for_r3_and_for_r5() {
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3,
        (1 << 34) | zero_extended(LV1_NO_ENTRY)
    );
}

/// The 4.93 kernel's boot call passes the mask 1
/// [OFW-4.93 lv2_kernel a:0x800000000004f22c].
#[test]
fn the_type_1_mask_accepts_the_kernels_boot_mask_and_no_bit_above_2() {
    assert_eq!(LOGICAL_SPE_TYPE_1_TRANSITION_MASK, 7);
    assert_eq!(1 & !LOGICAL_SPE_TYPE_1_TRANSITION_MASK, 0);
    assert_ne!(0b1000 & !LOGICAL_SPE_TYPE_1_TRANSITION_MASK, 0);
}
