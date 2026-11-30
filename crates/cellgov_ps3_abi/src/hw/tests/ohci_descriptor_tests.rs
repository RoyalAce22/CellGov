use super::*;

#[test]
fn the_fields_of_ed_dword_0_are_disjoint_and_fill_bits_26_to_0() {
    let fields = [ED_FA, ED_EN, ED_D, ED_S, ED_K, ED_F, ED_MPS];
    let mut union = 0;
    for field in fields {
        assert_eq!(union & field, 0, "0x{field:08X} overlaps another field");
        union |= field;
    }
    assert_eq!(union, 0x07FF_FFFF);
}

#[test]
fn the_bits_of_head_p_split_into_the_pointer_two_zero_bits_c_and_h() {
    assert_eq!(ED_POINTER & (ED_HEAD_P_C | ED_HEAD_P_H), 0);
    assert_eq!(ED_POINTER | ED_HEAD_P_C | ED_HEAD_P_H, 0xFFFF_FFF3);
}

#[test]
fn the_ed_dwords_tile_the_16_byte_descriptor() {
    let dwords = [ED_CONTROL, ED_TAIL_P, ED_HEAD_P, ED_NEXT_ED];
    for (i, offset) in dwords.into_iter().enumerate() {
        assert_eq!(offset, 4 * i as u64);
    }
    assert_eq!(ED_NEXT_ED + 4, ED_BYTES);
}

#[test]
fn the_hcca_fields_follow_the_interrupt_table_without_a_gap() {
    let table_end = HCCA_INTERRUPT_TABLE + HCCA_INTERRUPT_LISTS * HCCA_INTERRUPT_ENTRY_BYTES;
    assert_eq!(table_end, HCCA_FRAME_NUMBER);
    assert_eq!(HCCA_FRAME_NUMBER + 2, HCCA_PAD1);
    assert_eq!(HCCA_PAD1 + 2, HCCA_DONE_HEAD);
    assert_eq!(HCCA_DONE_HEAD + HCCA_DONE_HEAD_BYTES, HCCA_RESERVED);
    // [OHCI p:34 s:4.4.1] The 116 reserved bytes at 88h end at FCh.
    assert_eq!(HCCA_RESERVED + HCCA_RESERVED_BYTES, 0xFC);
}
