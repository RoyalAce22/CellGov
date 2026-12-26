use super::tests::{answer_of, changed, put, refused, LPAR};
use super::*;
use crate::group::device_bus::IoSegment;
use crate::group::memory::region::MemoryRegion;
use cellgov_ps3_abi::lv1::device_bus::KERNEL_IOPTE_FLAGS;

#[test]
fn a_put_of_a_page_larger_than_the_regions_pages_gets_the_alignment_error() {
    const REGION: u64 = 1 << 41;
    let region = |page_size_exp| MemoryRegion {
        lpar_address: REGION,
        size: 0x10_0000,
        page_size_exp,
        unit_id: 0,
        counter: 1,
    };
    let page = IoPage {
        segment: 0,
        page: 0,
    };
    let written = |lpar_address| {
        changed(DeviceBusChange::IoPageTableEntryWritten(IoPageTableEntry {
            page,
            lpar_address,
            io_id: 1,
            flags: KERNEL_IOPTE_FLAGS,
        }))
    };
    let cleared = || changed(DeviceBusChange::IoPageTableEntryCleared(page));
    // The region's method compares the segment's page shift with the region's
    // page size exponent [OFW-4.93 lv1 a:0x2DE008-0x2DE01C], and the write
    // function gives -23 [OFW-4.93 lv1 a:0x2D82F0-0x2D82FC].
    let alignment = || answer_of(0x0000_0000_FFFF_FFE9);
    let map = |lpar| put(0, lpar, 1, KERNEL_IOPTE_FLAGS);
    let clear = |lpar| put(0, lpar, 1, 0);
    let real_mode = refused(&map(0), REAL_MODE_PAGE_SIZE.what);
    // lv1's lookup ends a region at its base plus its size
    // [OFW-4.93 lv1 a:0x2CE798-0x2CE7A8].
    let end = REGION + 0x10_0000;
    let past_the_end = refused(&map(end), OTHER_MEMORY.what);
    // (page shift of the segment, page size exponent of the region, call, answer)
    let cases = [
        (12, 16, map(REGION), written(REGION)),
        (12, 16, map(LPAR), written(LPAR)),
        (16, 16, map(REGION), written(REGION)),
        (16, 16, map(LPAR), written(LPAR)),
        (24, 16, map(0), real_mode),
        (24, 16, clear(0), cleared()),
        (20, 16, map(0x80_0000), written(0x80_0000)),
        (20, 16, map(REGION), alignment()),
        (20, 16, map(end), past_the_end),
        (20, 16, clear(REGION), cleared()),
        (20, 20, map(REGION), written(REGION)),
        (24, 20, map(REGION), alignment()),
    ];
    assert_eq!(cases.len(), 12);
    for (page_shift, page_size_exp, call, expected) in cases {
        let mut state = DeviceBusState::default();
        state.apply(DeviceBusChange::IoSegmentAllocated(IoSegment {
            index: 0,
            size: 0x1000_0000,
            page_shift,
        }));
        let mut memory = MemoryState::default();
        memory.create(region(page_size_exp));
        assert_eq!(
            put_iopte(&call, Some("4.93"), &state, &memory),
            expected,
            "shift {page_shift} exponent {page_size_exp} {:x?}",
            &call.inputs[..5]
        );
    }
}
