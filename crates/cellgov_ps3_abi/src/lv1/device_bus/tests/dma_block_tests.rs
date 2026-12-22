use super::*;

#[test]
fn the_block_size_is_the_scaled_size_capped_at_a_segment_and_wraps_at_64_bits() {
    // The scale uses the larger of the size and the page size, up to one segment [OFW-4.93 lv1 a:0x22A460-0x22A4C4].
    // The product uses its low 64 bits [OFW-4.93 lv1 a:0x22A4EC-0x22A4FC].
    // A size of at least 2^28 skips multiplication [OFW-4.93 lv1 a:0x22A42C-0x22A45C].
    // (size, page shift, scale, block size)
    let cases = [
        (0x4_0000, 16, 0, Some(0x4_0000)),
        (0x1000, 24, 0, Some(0x100_0000)),
        (0x1000, 16, 0x80, Some(0x80_0000)),
        (0x1000, 16, 1 << 48, Some(0)),
        (0x100_0000, 24, 0x80, Some(DMA_BLOCK_SIZE_MAX)),
        (DMA_BLOCK_SIZE_MAX, 24, 1 << 36, Some(DMA_BLOCK_SIZE_MAX)),
        (DMA_BLOCK_SIZE_MAX + 1, 16, 0, None),
    ];
    assert_eq!(cases.len(), 7);
    for (size, page_shift, scale, block) in cases {
        assert_eq!(
            dma_block_size(size, page_shift, scale),
            block,
            "0x{size:X} shift {page_shift} scale 0x{scale:X}"
        );
    }
}

#[test]
fn each_dma_region_handler_firmware_has_an_allocator_for_each_answered_device() {
    assert!(!DMA_REGION_HANDLERS.is_empty());
    for handler in DMA_REGION_HANDLERS {
        for device in [0].into_iter().chain(DMA_SLOT_DEVICES) {
            let allocator = dma_allocator(handler.firmware, 1, device)
                .unwrap_or_else(|| panic!("{} device {device}", handler.firmware));
            assert_eq!(
                (allocator.firmware, allocator.bus, allocator.device),
                (handler.firmware, 1, device)
            );
        }
    }
}
