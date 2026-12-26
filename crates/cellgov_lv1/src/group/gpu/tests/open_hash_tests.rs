use super::*;
use cellgov_mem::lanes::{contribution, LaneIndex};

/// The state of an open with `r3`, whose regions are at the addresses 11
/// to 14.
fn opened(r3: u64) -> GpuState {
    let mut state = GpuState::default();
    state.apply(GpuChange::Opened {
        open: GpuOpen { r3 },
        regions: GpuRegions {
            local_memory: 11,
            lv1_area: 12,
            kept_area: 13,
            register_area: 14,
        },
    });
    state
}

/// The lane of a field of object 0 of `source`.
fn lane(source: u8, field: u8, slot: u64, value: u64) -> u128 {
    contribution(LaneIndex::new(source, 0, field, slot), value)
}

/// The sum of the lanes of object 0 of `source`, each a field and its
/// value.
fn object_term(source: u8, lanes: &[(u8, u64)]) -> u128 {
    lanes.iter().fold(0, |sum, &(field, value)| {
        sum.wrapping_add(lane(source, field, 0, value))
    })
}

#[test]
fn gpu_open_sync_term_lane_vector_golden() {
    let regions = object_term(217, &[(0, 1), (1, 11), (2, 12), (3, 13), (4, 14)]);
    // Each head of a new open has the flip mode 2 and a cursor at row 1
    // with the format 1.
    let device = [0, 1].iter().fold(lane(223, 0, 0, 1), |sum, &head| {
        [(2, 2), (5, 0x1_0000), (6, 1)]
            .iter()
            .fold(sum, |sum, &(field, value)| {
                sum.wrapping_add(lane(223, field, head, value))
            })
    });
    // Head 0 of a new open has the output 0, and head 1 the output 1.
    let display = lane(226, 0, 0, 1).wrapping_add(lane(226, 1, 1, 1));
    let regions = regions.wrapping_add(device).wrapping_add(display);
    assert_eq!(GpuState::default().sync_term(), 0);
    let open = object_term(216, &[(0, 1), (1, 5)]);
    assert_eq!(opened(5).sync_term(), open.wrapping_add(regions));
    let presence = object_term(216, &[(0, 1)]);
    assert_eq!(opened(0).sync_term(), presence.wrapping_add(regions));
}
