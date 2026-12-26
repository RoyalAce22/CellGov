use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

/// [OFW-4.93 lv1 a:0x214DAC-0x214DD8] gives slot 2 the I/O segment 10.
#[test]
fn a_context_sync_term_lane_vector_golden() {
    let mut state = GpuState::default();
    state.apply(GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 7,
            system_mode: 0x820,
        },
    });
    let entry = IoPageTableEntry {
        page: IoPage {
            segment: 10,
            page: 3,
        },
        lpar_address: 0x5000_0010_0000,
        io_id: 1,
        flags: 0xE000_0000_0000_0000,
    };
    let context = [
        (219, 2, 0, 1),
        (219, 2, 1, 7),
        (219, 2, 2, 0x820),
        (222, 2, 0, 1),
    ];
    let segment = [
        (220, 10, 0, 1),
        (220, 10, 1, 10),
        (220, 10, 2, 0x1000_0000),
        (220, 10, 3, 20),
    ];
    let page = [
        (221, 0xA_0003, 0, 1),
        (221, 0xA_0003, 1, 10),
        (221, 0xA_0003, 2, 3),
        (221, 0xA_0003, 3, 0x5000_0010_0000),
        (221, 0xA_0003, 4, 1),
        (221, 0xA_0003, 5, 0xE000_0000_0000_0000),
    ];
    let term = |lanes: &[(u8, u64, u8, u64)]| {
        lanes
            .iter()
            .fold(0u128, |sum, &(source, object, field, value)| {
                sum.wrapping_add(contribution(
                    LaneIndex::new(source, object, field, 0),
                    value,
                ))
            })
    };
    let unmapped = term(&context).wrapping_add(term(&segment));
    assert_eq!(state.sync_term(), unmapped);
    state.apply(GpuChange::IoPageMapped(entry));
    assert_eq!(state.sync_term(), unmapped.wrapping_add(term(&page)));
    state.apply(GpuChange::IoPageCleared(entry.page));
    assert_eq!(state.sync_term(), unmapped);
}
