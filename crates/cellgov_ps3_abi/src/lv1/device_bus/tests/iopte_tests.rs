use super::*;
use crate::lv1::device_bus::DMA_MAP_FLAGS_MASK;

/// [OFW-4.93 lv1 a:0x2D7E9C-0x2D7F34] checks the address space, the range
/// of the bus address, the I/O id, then the flags, each at 64 bits.
#[test]
fn each_put_iopte_check_gets_its_marked_status_in_lv1_order() {
    let top = 1 << IO_ADDRESS_SPACE_SHIFT;
    let cases = [
        ((0, 0, 1, KERNEL_IOPTE_FLAGS), None),
        (
            (0, top - 1, PUT_IOPTE_IO_ID_MAX, PUT_IOPTE_FLAGS_MASK),
            None,
        ),
        ((0, 0x1000, 0, 0), None),
        ((0, 0x1000, 0x7FF, 0), None),
        ((1, top, u64::MAX, u64::MAX), Some(IO_SEGMENT_NO_SPACE_R3)),
        ((1 << 32, 0, 1, 0), Some(IO_SEGMENT_NO_SPACE_R3)),
        ((0, top, u64::MAX, u64::MAX), Some(PUT_IOPTE_ADDRESS_R3)),
        ((0, u64::MAX, 1, 0), Some(PUT_IOPTE_ADDRESS_R3)),
        (
            (0, 0, PUT_IOPTE_IO_ID_MAX + 1, u64::MAX),
            Some(PUT_IOPTE_IO_ID_R3),
        ),
        ((0, 0, 0x800, 0), Some(PUT_IOPTE_IO_ID_R3)),
        ((0, 0, 1 << 32, 0), Some(PUT_IOPTE_IO_ID_R3)),
        ((0, 0, 1, 0x400), Some(PUT_IOPTE_FLAGS_R3)),
        ((0, 0, 1, 0x0400_0000_0000_0000), Some(PUT_IOPTE_FLAGS_R3)),
        ((0, 0, 1, 1), Some(PUT_IOPTE_FLAGS_R3)),
    ];
    assert_eq!(cases.len(), 14);
    for ((space, address, io_id, flags), r3) in cases {
        assert_eq!(
            put_iopte_check_r3(space, address, io_id, flags),
            r3,
            "{space:#x} {address:#x} {io_id:#x} {flags:#x}"
        );
    }
}

#[test]
fn the_put_iopte_statuses_mark_their_registers() {
    // Each marked status combines a register bit with a zero-extended error code.
    //
    // - Bit 33 marks `r4`.
    // - Bit 35 marks `r6`.
    // - Bit 36 marks `r7`.
    //
    // The error code is `-17` or `-6`.
    assert_eq!(PUT_IOPTE_ADDRESS_R3, 0x0000_0002_FFFF_FFEF);
    assert_eq!(PUT_IOPTE_IO_ID_R3, 0x0000_0008_FFFF_FFEF);
    assert_eq!(PUT_IOPTE_FLAGS_R3, 0x0000_0010_FFFF_FFEF);
    assert_eq!(PUT_IOPTE_NO_ENTRY_R3, 0x0000_0002_FFFF_FFFA);
}

#[test]
fn the_put_iopte_flags_mask_is_the_dma_map_mask_and_holds_the_kernel_flags() {
    // map_device_dma_region's handler repeats the same flags check.
    assert_eq!(PUT_IOPTE_FLAGS_MASK, DMA_MAP_FLAGS_MASK);
    assert_eq!(KERNEL_IOPTE_FLAGS & !PUT_IOPTE_FLAGS_MASK, 0);
    assert_ne!(KERNEL_IOPTE_FLAGS & IOPTE_PP_MASK, 0);
}
