use super::*;

/// [OFW-4.93 lv1 a:0x20EC24-0x20EC30] `oris 0xffff; ori 0xffef` on 0;
/// [OFW-4.93 lv1 a:0x20C69C-0x20C6A4] `li 0; oris 0xffff; ori 0xfffa`;
/// [OFW-4.93 lv1 a:0x20C68C-0x20C694] `li 0; oris 0xffff; ori 0xfff7`;
/// [OFW-4.93 lv1 a:0x20C5E0-0x20C5E8] `li 0; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x20F010-0x20F018] `li 0; oris 0xffff; ori 0xffef`.
#[test]
fn each_gpu_check_r3_is_its_status_zero_extended() {
    #[rustfmt::skip]
    let cases = [
        ("GPU_MEMORY_ALLOCATE_R3", GPU_MEMORY_ALLOCATE_R3, 0x0000_0000_FFFF_FFEF),
        ("GPU_OPEN_BOOT_MODE_R3", GPU_OPEN_BOOT_MODE_R3, 0x0000_0000_FFFF_FFEF),
        ("GPU_OPEN_BUSY_R3", GPU_OPEN_BUSY_R3, 0x0000_0000_FFFF_FFF7),
        ("GPU_OPEN_DISABLED_R3", GPU_OPEN_DISABLED_R3, 0x0000_0000_FFFF_FFFA),
        ("GPU_OPEN_SLOT_R3", GPU_OPEN_SLOT_R3, 0x0000_0000_FFFF_FFEF),
    ];
    assert_eq!(cases.len(), 5);
    for (name, r3, expected) in cases {
        assert_eq!(r3, expected, "{name}: {r3:#x}");
    }
}

/// [OFW-4.93 lv1 a:0x20E964] `cmpldi 3`; [OFW-4.93 lv1 a:0x20C590]
/// `cmpldi 1` with `ble`; [OFW-4.93 lv1 a:0x20C5B8] `cmpwi 255`;
/// [OFW-4.93 lv1 a:0x20C5C0] `cmpldi 0xf` with `bgt`.
#[test]
fn the_gpu_open_bounds_are_the_handler_compares() {
    assert_eq!(GPU_OPEN_BOOT_MODE_MAX, 3);
    assert_eq!(GPU_OPEN_RSX_ENABLE_MIN, 2);
    assert_eq!(GPU_NO_OWNER, 0xFF);
    assert_eq!(GPU_SLOTS, 16);
}
