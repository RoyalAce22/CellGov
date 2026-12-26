use super::*;

/// [OFW-4.93 lv1 a:0x214CF4-0x214D60] makes two segments for bit 0x400;
/// [OFW-4.93 lv1 a:0x214DAC-0x214DD8] makes one without it;
/// [OFW-4.93 lv1 a:0x214EC0-0x214F20] picks the page size by bit 0x2.
#[test]
fn the_slot_and_the_system_mode_give_the_window_and_the_page_size() {
    let cases = [
        (0, 0x820, 0x8000_0000, 0x1000_0000, 20),
        (1, 0x200, 0x9000_0000, 0x1000_0000, 20),
        (2, 0x2, 0xA000_0000, 0x1000_0000, 16),
        (0, 0x400, 0x8000_0000, 0x2000_0000, 20),
        (1, 0x402, 0xA000_0000, 0x2000_0000, 16),
        (2, !0x402, 0xA000_0000, 0x1000_0000, 20),
        (2, u64::MAX, 0xC000_0000, 0x2000_0000, 16),
    ];
    for (slot, mode, address, size, page_shift) in cases {
        assert_eq!(
            (
                gpu_context_io_window(slot, mode),
                gpu_context_io_page_shift(mode)
            ),
            (GpuIoWindow { address, size }, page_shift),
            "slot {slot} mode {mode:#x}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x213AA4-0x213AA8] `li -1; rldicr 0,2`;
/// [OFW-4.93 lv1 a:0x213A70-0x213A8C] `li 0; oris 0xffff; ori 0xffef`.
#[test]
fn the_default_flags_and_the_failure_r3_are_the_handler_s_constants() {
    assert_eq!(GPU_CONTEXT_IOMAP_DEFAULT_FLAGS, 0xE000_0000_0000_0000);
    assert_eq!(GPU_CONTEXT_IOMAP_R3, 0xFFFF_FFEF);
}
