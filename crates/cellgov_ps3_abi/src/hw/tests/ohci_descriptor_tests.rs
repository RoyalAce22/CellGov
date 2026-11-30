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

#[test]
fn each_ed_dword_0_field_sits_at_its_bits_of_figure_4_1() {
    // [OHCI p:16 s:4.2.1] MPS in 26:16, F in 15, K in 14, S in 13, D in 12:11, EN in 10:7, FA in 6:0.
    assert_eq!(ED_FA, 0x0000_007F);
    assert_eq!(ED_EN, 0x0000_0780);
    assert_eq!(ED_D, 0x0000_1800);
    assert_eq!(ED_S, 0x0000_2000);
    assert_eq!(ED_K, 0x0000_4000);
    assert_eq!(ED_F, 0x0000_8000);
    assert_eq!(ED_MPS, 0x07FF_0000);
}

#[test]
fn head_p_halted_is_bit_0_and_toggle_carry_is_bit_1() {
    assert_eq!(ED_HEAD_P_H, 0x1);
    assert_eq!(ED_HEAD_P_C, 0x2);
}

#[test]
fn the_interrupt_table_is_32_dword_entries_from_offset_0() {
    assert_eq!(HCCA_INTERRUPT_TABLE, 0);
    assert_eq!(HCCA_INTERRUPT_LISTS, 32);
    assert_eq!(HCCA_INTERRUPT_ENTRY_BYTES, 4);
}

#[test]
fn usb_operational_is_hcfs_10b_and_the_list_filled_bits_are_bits_1_and_2() {
    // [OHCI p:111 s:7.1.2] HCFS 10b is USBOPERATIONAL, in bits 7:6 of HcControl.
    assert_eq!(HCFS_USB_OPERATIONAL, 0b10 << 6);
    // [OHCI p:112 s:7.1.3] CLF is bit 1 and BLF is bit 2 of HcCommandStatus.
    assert_eq!(HC_COMMAND_STATUS_CLF, 0x2);
    assert_eq!(HC_COMMAND_STATUS_BLF, 0x4);
}
