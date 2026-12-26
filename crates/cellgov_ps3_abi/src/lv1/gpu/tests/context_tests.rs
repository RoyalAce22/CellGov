use super::*;

/// [OFW-4.93 lv1 a:0x214EC8-0x214ED8] `xoris 0x5555; xori 0x5555`.
#[test]
fn a_context_handle_is_the_slot_xor_the_context_word() {
    let cases = [(0, 0x5555_5555), (1, 0x5555_5554), (2, 0x5555_5557)];
    for (slot, handle) in cases {
        assert_eq!(gpu_context_handle(slot), handle, "{slot}");
    }
}

/// [OFW-4.93 lv1 a:0x20F9D0] `clrldi 32`;
/// [OFW-4.93 lv1 a:0x211608-0x211614] `xoris 0x5a5a; xori 0x5a5a`.
#[test]
fn a_memory_handle_names_its_slot_by_its_low_word() {
    let cases = [
        (gpu_memory_handle(0), 0),
        (gpu_memory_handle(15), 15),
        (0xFFFF_FFFF_5A5A_5A5B, 1),
        (0, 0x5A5A_5A5A),
    ];
    for (handle, slot) in cases {
        assert_eq!(gpu_memory_handle_slot(handle), slot, "{handle:#x}");
    }
}

#[test]
fn the_units_of_every_slot_fit_in_the_regions_of_the_open() {
    let [_, lv1_area, kept_area, register_area] = GPU_OPEN_REGION_SIZES;
    let slots = u64::from(GPU_CONTEXT_SLOTS);
    assert_eq!(slots * GPU_DRIVER_INFO_BYTES, lv1_area);
    assert!(slots * GPU_REPORTS_BYTES <= kept_area);
    assert!(slots * GPU_DMA_CONTROL_BYTES <= register_area);
}

/// [OFW-4.93 lv1 a:0x20F860-0x20F868] `li 0; oris 0xffff; ori 0xffef`;
/// [OFW-4.93 lv1 a:0x20FA0C] `li -2`.
#[test]
fn only_the_full_r3_is_sign_extended() {
    assert_eq!(GPU_CONTEXT_ALLOCATE_R3, 0xFFFF_FFEF);
    assert_eq!(GPU_CONTEXT_ALLOCATE_FULL_R3, 0xFFFF_FFFF_FFFF_FFFE);
}
