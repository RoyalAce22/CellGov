use super::*;

#[test]
fn the_control_bits_give_the_words_that_the_kernel_stores_and_compares() {
    let stores = [
        // [OFW-4.93 lv2_kernel a:0x8000000000036C4C-0x8000000000036C50]
        (MFC_CNTL_SC, 1),
        // [OFW-4.93 lv2_kernel a:0x8000000000036C80-0x8000000000036C8C]
        (MFC_CNTL_DH | MFC_CNTL_PC, 0x8_0000_8000),
        // [OFW-4.93 lv2_kernel a:0x8000000000037D58-0x8000000000037D68]
        (MFC_CNTL_R | MFC_CNTL_SM, 0x1_0000_0010),
        // [OFW-4.93 lv2_kernel a:0x8000000000036C74-0x8000000000036C78]
        (MFC_CNTL_SS, 768),
        // [OFW-4.93 lv2_kernel a:0x8000000000036CB0-0x8000000000036CB8]
        (MFC_CNTL_PS, 0x300_0000),
    ];
    for (bits, word) in stores {
        assert_eq!(bits, word, "{word:#x}");
    }
}

#[test]
fn the_readers_ascend_and_only_a_row_of_the_firmware_narrows_a_load() {
    assert!(SPU_AREA_READERS.is_sorted_by(|a, b| a.reader < b.reader));
    let first = 0x8000_0000_0003_6BD0;
    // The load keeps R of SPU_Status alone.
    // [OFW-4.93 lv2_kernel a:0x8000000000036BD0-0x8000000000036BD8]
    assert_eq!(kept_bits("4.93", first), 1);
    assert_eq!(kept_bits("4.93", first + 4), u64::MAX);
    assert_eq!(kept_bits("4.92", first), u64::MAX);
}
