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
    let rows = [
        // [OFW-4.93 lv2_kernel a:0x80000000000355C0-0x80000000000355C4]
        ("4.93", 0x8000_0000_0003_55C0, u64::MAX),
        // [OFW-4.93 lv2_kernel a:0x8000000000036204-0x800000000003620C]
        ("4.93", 0x8000_0000_0003_6204, 0x1000_0002),
        // [OFW-4.93 lv2_kernel a:0x8000000000036BD0-0x8000000000036BD8]
        ("4.93", first, 1),
        ("4.93", first + 4, u64::MAX),
        ("4.92", first, u64::MAX),
        // [OFW-4.93 lv2_kernel a:0x800000000003A654-0x800000000003A65C]
        ("4.93", 0x8000_0000_0003_A654, u64::MAX),
        // [OFW-4.93 lv2_kernel a:0x8000000000044594-0x800000000004459C]
        ("4.93", 0x8000_0000_0004_4594, 0x300_0000),
    ];
    for (firmware, pc, kept) in rows {
        assert_eq!(kept_bits(firmware, pc), kept, "{firmware} {pc:#x}");
    }
}

/// [SPU-ISA p:31 s:3 Table 3-1] the limits of 256 KB, 128 KB, 64 KB and 32 KB.
#[test]
fn a_storage_limit_is_a_mask_of_low_ones_inside_the_local_store() {
    use crate::hw::spu::is_local_store_limit;
    for limit in [0x3_FFFF, 0x1_FFFF, 0xFFFF, 0x7FFF, 0xF] {
        assert!(is_local_store_limit(limit), "{limit:#x}");
    }
    for limit in [0, 0x7, 0x10, 0x3_FFFE, 0x2_FFFF, 0x7_FFFF, u32::MAX] {
        assert!(!is_local_store_limit(limit), "{limit:#x}");
    }
}
