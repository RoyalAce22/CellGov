use super::*;
use crate::lv1::memory::region_address;
use crate::lv1::r3_marks::high_word_marked;
use crate::lv1::status::{
    LV1_ILLEGAL_PARAMETER_VALUE, LV1_NO_ENTRY, LV1_TYPE_MISMATCH, LV1_WRONG_STATE,
};

#[test]
fn each_check_result_marks_its_argument_over_the_status_lv1_builds() {
    assert_eq!(
        IRQ_STATE_BITMAP_PPE_ID_R3,
        high_word_marked(0b001, LV1_NO_ENTRY)
    );
    assert_eq!(
        IRQ_STATE_BITMAP_THREAD_R3,
        high_word_marked(0b010, LV1_NO_ENTRY)
    );
    assert_eq!(
        IRQ_STATE_BITMAP_NOT_REGISTERED_R3,
        high_word_marked(0, LV1_WRONG_STATE)
    );
    assert_eq!(
        IRQ_STATE_BITMAP_ALIGNMENT_R3,
        high_word_marked(0b100, LV1_ILLEGAL_PARAMETER_VALUE)
    );
    assert_eq!(
        IRQ_STATE_BITMAP_NO_REGION_R3,
        high_word_marked(0b100, LV1_NO_ENTRY)
    );
    assert_eq!(
        IRQ_STATE_BITMAP_REGION_R3,
        high_word_marked(0b100, LV1_TYPE_MISMATCH)
    );
}

/// Linux `struct ps3_bmp`: four status doublewords, then the mask
/// doubleword and three unused ones.
#[test]
fn a_bitmap_is_64_bytes_of_which_the_first_32_are_status() {
    assert_eq!(IRQ_STATE_BITMAP_BYTES, 64);
    assert_eq!(IRQ_STATUS_BYTES, 32);
}

#[test]
fn the_handler_takes_an_8_byte_aligned_bitmap_for_one_of_2_threads() {
    assert_eq!(IRQ_STATE_BITMAP_ALIGN, 8);
    assert_eq!(THREADS_PER_LOGICAL_PPE, 2);
}

#[test]
fn an_address_with_size_exponent_0_below_bit_42_looks_up_the_region_at_0() {
    assert_eq!(region_lookup_base(0), 0);
    assert_eq!(region_lookup_base(0x0036_9140), 0);
    assert_eq!(region_lookup_base((1 << 42) - 8), 0);
}

#[test]
fn an_address_with_size_exponent_0_keeps_its_bits_from_bit_48() {
    assert_eq!(
        region_lookup_base(0x0001_0000_0036_9140),
        0x0001_0000_0000_0000
    );
}

#[test]
fn the_top_address_has_size_exponent_63_and_keeps_only_bit_63() {
    assert_eq!(region_lookup_base(u64::MAX), 1 << 63);
}

#[test]
fn an_address_in_an_encoded_region_looks_up_the_region_address() {
    let region = region_address(0x10_0000, 2).expect("a 1 MiB region at counter 2");
    assert_eq!(region, 0x5000_0020_0000);
    assert_eq!(region_lookup_base(region), region);
    assert_eq!(region_lookup_base(region + 0xF_FFF8), region);
    assert_eq!(region_lookup_base(region + 0x10_0000), region + 0x10_0000);
}
