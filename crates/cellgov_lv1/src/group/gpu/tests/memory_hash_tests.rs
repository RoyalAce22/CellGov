use super::super::memory::GpuMemoryShare;
use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

#[test]
fn a_memory_allocation_sync_term_lane_vector_golden() {
    let share = |amount, first, units| GpuMemoryShare {
        amount,
        first,
        units,
    };
    let allocation = GpuMemoryAllocation {
        lpar_address: 7,
        shares: [
            share(0x20_0000, 3, 2),
            share(0x400, 4, 1),
            share(0x1000, 5, 1),
            share(1, 6, 1),
            share(2, 0, 2),
        ],
    };
    let mut state = GpuState::default();
    state.apply(GpuChange::MemoryAllocated {
        slot: 9,
        allocation,
    });
    let lanes = [
        (0, 0, 1),
        (1, 0, 7),
        (2, 0, 0x20_0000),
        (2, 1, 0x400),
        (2, 2, 0x1000),
        (2, 3, 1),
        (2, 4, 2),
        (3, 0, 3),
        (3, 1, 4),
        (3, 2, 5),
        (3, 3, 6),
    ];
    let sum = lanes.iter().fold(0u128, |sum, &(field, index, value)| {
        sum.wrapping_add(contribution(LaneIndex::new(218, 9, field, index), value))
    });
    assert_eq!(state.sync_term(), sum);
}
