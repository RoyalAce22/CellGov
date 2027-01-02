use super::*;
use crate::lv1::status::{LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY};

#[test]
fn the_mask_refusal_is_minus_17_with_bit_1_of_the_high_word_set() {
    // [OFW-4.93 lv1 a:0x2FA4FC-0x2FA528]
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_MASK_R3,
        (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

#[test]
fn the_class_failures_are_minus_6_marked_for_r3_and_for_r5() {
    // [OFW-4.93 lv1 a:0x2FCBE4-0x2FCBF0]
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3,
        (1 << 32) | zero_extended(LV1_NO_ENTRY)
    );
    // [OFW-4.93 lv1 a:0x2FCD78-0x2FCD84]
    assert_eq!(
        SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3,
        (1 << 34) | zero_extended(LV1_NO_ENTRY)
    );
}

#[test]
fn a_new_spe_of_each_type_passes_the_call_function() {
    // The call function tests bits 25 through 27 at offset 184 [OFW-4.93 lv1 a:0x2F9A98-0x2F9AE8].
    // The type 0 worker supplies 0x0001000000000000 [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8].
    // The type 1 worker supplies 0x0002000000000000 [OFW-4.93 lv1 a:0x315928-0x315948].
    // The type 2 worker supplies 0x0003000000000000 [OFW-4.93 lv1 a:0x318750-0x318770].
    assert_eq!(SPE_CALL_BUSY_BITS, 0x0000_0070_0000_0000);
    let flags: Vec<Option<u64>> = (0..=3)
        .map(|spe_type| logical_spe_constructed_flags("4.93", spe_type))
        .collect();
    assert_eq!(
        flags,
        [
            Some(0x0001_0000_0000_0000),
            Some(0x0002_0000_0000_0000),
            Some(0x0003_0000_0000_0000),
            None
        ]
    );
    for value in flags.into_iter().flatten() {
        assert_eq!(value & SPE_CALL_BUSY_BITS, 0, "{value:#x}");
    }
    for spe_type in [LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_1, LOGICAL_SPE_TYPE_2] {
        assert_eq!(
            logical_spe_constructed_flags("4.92", spe_type),
            None,
            "type {spe_type}"
        );
    }
}

#[test]
fn each_type_accepts_the_mask_that_its_worker_stores() {
    // The workers store 7 for type 0 [OFW-4.93 lv1 a:0x2FB844-0x2FB84C],
    // 7 for type 1 [OFW-4.93 lv1 a:0x3159C4-0x3159CC] and 31 for type 2
    // [OFW-4.93 lv1 a:0x3187DC-0x3187E4].
    let masks: Vec<Option<u64>> = (0..=3)
        .map(|spe_type| logical_spe_transition_mask("4.93", spe_type))
        .collect();
    assert_eq!(masks, [Some(7), Some(7), Some(31), None]);
    for spe_type in 0..=2 {
        assert_eq!(
            logical_spe_transition_mask("4.92", spe_type),
            None,
            "type {spe_type}"
        );
    }
}
