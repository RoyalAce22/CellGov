//! The caching attribute of the lock line a refused command names.

use cellgov_mem::{GuestMemory, PageSize, Region};

use super::line_inhibited;

#[test]
fn a_line_is_inhibited_when_it_touches_a_caching_inhibited_region() {
    // A lock line is caching-inhibited when any of its 128 bytes lies in a
    // caching-inhibited region, whatever byte of the line the address names,
    // as the SPU's issue check reads it.
    const CACHED: u64 = 0x1000_0000;
    const INHIBITED: u64 = 0x1001_0000;
    let memory = GuestMemory::from_regions(vec![
        Region::new(CACHED, 0x1_0000, "cached", PageSize::Page64K),
        Region::new(INHIBITED, 0x1_0000, "inhibited", PageSize::Page64K).with_caching_inhibited(),
    ])
    .expect("the regions sit end to end");
    // (address, whether its line is caching-inhibited). Sorted by address.
    let rows = [
        (CACHED, false),
        (INHIBITED - 0x80, false),
        (INHIBITED - 0x6C, false),
        (INHIBITED, true),
        (INHIBITED + 0x14, true),
        (INHIBITED + 0xFF80, true),
        (INHIBITED + 0x1_0000, false),
    ];
    for (ea, want) in rows {
        assert_eq!(line_inhibited(&memory, ea), want, "address 0x{ea:x}");
    }
}
