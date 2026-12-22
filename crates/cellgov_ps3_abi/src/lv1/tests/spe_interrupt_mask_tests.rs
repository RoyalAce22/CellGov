use super::*;
use crate::lv1::status::LV1_ILLEGAL_PARAMETER_VALUE;

#[test]
fn the_class_refusal_is_minus_17_with_bit_1_of_the_high_word_set() {
    // [OFW-4.93 lv1 a:0x2FE500-0x2FE50C]
    assert_eq!(
        SET_SPE_INTERRUPT_MASK_CLASS_R3,
        (1 << 33) | zero_extended(LV1_ILLEGAL_PARAMETER_VALUE)
    );
}

#[test]
fn lv1_clears_two_bits_of_a_class_0_mask_and_no_bit_of_class_1_or_2() {
    // [OFW-4.93 lv1 a:0x329A98-0x329AAC].
    assert_eq!(!SPE_INTERRUPT_CLASS_MASKS[0], 0x0000_0001_0000_0008);
    assert_eq!(SPE_INTERRUPT_CLASS_MASKS[1..], [u64::MAX; 2]);
}

#[test]
fn lv1_keeps_each_bit_of_the_kernels_boot_masks() {
    // [OFW-4.93 lv2_kernel a:0x800000000004f81c]
    // [OFW-4.93 lv2_kernel a:0x800000000004f73c]
    // [OFW-4.93 lv2_kernel a:0x800000000004f7e4].
    let boot_masks = [7, 3, 7];
    for (class, mask) in boot_masks.into_iter().enumerate() {
        assert_eq!(
            mask & SPE_INTERRUPT_CLASS_MASKS[class],
            mask,
            "class {class}"
        );
    }
}
