use super::*;
use crate::{GpuHeadFlip, GpuQueuedFlip};
use cellgov_mem::lanes::{contribution, LaneIndex};

/// The sum of lanes, each a source, an object, a field, a slot and its
/// value.
fn term(lanes: &[(u8, u64, u8, u64, u64)]) -> u128 {
    lanes
        .iter()
        .fold(0, |sum, &(source, object, field, slot, value)| {
            sum.wrapping_add(contribution(
                LaneIndex::new(source, object, field, slot),
                value,
            ))
        })
}

fn opened() -> GpuState {
    let mut state = GpuState::default();
    state.apply(GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: 0,
            lv1_area: 0,
            kept_area: 0,
            register_area: 0,
        },
    });
    state.apply(GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 0,
            system_mode: 0,
        },
    });
    state
}

#[test]
fn an_attribute_change_sync_term_lane_vector_golden() {
    let cursor = GpuCursor {
        owner: Some(2),
        offset: 0x800,
        position: 0x3_0004,
        format: 2,
        shown: true,
    };
    // A field that the open sets has its old value, which the change
    // takes out of the sum.
    #[rustfmt::skip]
    let cases = [
        (
            GpuChange::FifoSetUp {
                slot: 2,
                fifo: GpuFifoSetup { put: 0x10, get: 0x20, reference: 0x30 },
            },
            vec![],
            vec![(222, 2, 1, 0, 1), (222, 2, 2, 0, 0x10), (222, 2, 3, 0, 0x20), (222, 2, 4, 0, 0x30)],
        ),
        (
            GpuChange::FlipStatusSet { slot: 2, index: 7, word: 0x8000_0000 },
            vec![], vec![(222, 2, 5, 7, 0x8000_0000)],
        ),
        (
            GpuChange::DisplayBufferSet {
                slot: 2, id: 3,
                buffer: Some(GpuDisplayBuffer { width: 5, height: 6, pitch: 7, offset: 8 }),
            },
            vec![],
            vec![
                (222, 2, 6, 3, 1), (222, 2, 7, 3, 5), (222, 2, 8, 3, 6),
                (222, 2, 9, 3, 7), (222, 2, 10, 3, 8),
            ],
        ),
        (
            GpuChange::InterruptCausesSet { slot: 2, causes: 0x105 },
            vec![], vec![(222, 2, 11, 0, 0x105)],
        ),
        (GpuChange::FifoPausesSet(4), vec![], vec![(223, 0, 1, 0, 4)]),
        (
            GpuChange::FlipModeSet { head: 1, mode: 1 },
            vec![(223, 0, 2, 1, 2)], vec![(223, 0, 2, 1, 1)],
        ),
        (
            GpuChange::CursorSet { head: 1, cursor },
            vec![(223, 0, 5, 1, 0x1_0000), (223, 0, 6, 1, 1)],
            vec![
                (223, 0, 3, 1, 3), (223, 0, 4, 1, 0x800), (223, 0, 5, 1, 0x3_0004),
                (223, 0, 6, 1, 2), (223, 0, 7, 1, 1),
            ],
        ),
        (
            GpuChange::DisplaySet(GpuDisplay {
                outputs: [1, 0],
                flip_checks: [false, true],
                coupled: true,
                registers_88280: [(0, 0), (7, 9)].into(),
            }),
            vec![(226, 0, 1, 1, 1)],
            vec![
                (226, 0, 1, 0, 1), (226, 0, 2, 1, 1), (226, 0, 3, 0, 1),
                (226, 0, 4, 0, 0x1_0000_0000), (226, 0, 4, 7, 0x1_0000_0009),
            ],
        ),
        (
            GpuChange::TileSet {
                index: 14,
                tile: GpuTile { region: 1, limit: 2, pitch: 3, format: 4 },
            },
            vec![],
            vec![
                (224, 14, 0, 0, 1), (224, 14, 1, 0, 1), (224, 14, 2, 0, 2),
                (224, 14, 3, 0, 3), (224, 14, 4, 0, 4),
            ],
        ),
        (
            GpuChange::ZcullSet {
                index: 7,
                zcull: GpuZcull {
                    region: 1, size: 2, start: 3, base: 4, offset: 5, status: [6, 7],
                },
            },
            vec![],
            vec![
                (224, 0x1_0007, 0, 0, 1), (224, 0x1_0007, 1, 0, 1), (224, 0x1_0007, 2, 0, 2),
                (224, 0x1_0007, 3, 0, 3), (224, 0x1_0007, 4, 0, 4), (224, 0x1_0007, 5, 0, 5),
                (224, 0x1_0007, 6, 0, 6), (224, 0x1_0007, 6, 1, 7),
            ],
        ),
    ];
    let mut flips = GpuFlips::default();
    // A head whose timer no flip waits for.
    flips.heads[0].timer = Some(GuestTicks::new(88));
    flips.heads[0].timed_output = 1;
    flips.heads[1] = GpuHeadFlip {
        next: 0x10,
        requested: 0x20,
        waits_for_timer: true,
        timer: Some(GuestTicks::new(77)),
        timed_output: 1,
    };
    flips.queued[6] = GpuQueuedFlip {
        slot: Some(2),
        buffer: 5,
    };
    const NONE: u64 = 0xFFFF_FFFF;
    // The state after an open adds no term. Each other state adds all of
    // its lanes.
    let mut flip_lanes = vec![(230, 0, 0, 0, 1)];
    flip_lanes.extend([(1, NONE), (2, NONE)].map(|(field, value)| (230, 0, field, 0, value)));
    let head_0 = [(4, 1), (5, 88), (6, 1)];
    flip_lanes.extend(head_0.map(|(field, value)| (230, 0, field, 0, value)));
    let head_1 = [(1, 0x10), (2, 0x20), (3, 1), (4, 1), (5, 77), (6, 1)];
    flip_lanes.extend(head_1.map(|(field, value)| (230, 0, field, 1, value)));
    let queues = (0..8).map(|head| (230, 0, 8, head, if head == 6 { 5 } else { NONE }));
    flip_lanes.extend(queues.chain([(230, 0, 7, 6, 3)]));
    let flip_case = (GpuChange::FlipsSet(flips), vec![], flip_lanes);
    for (change, old, new) in cases.into_iter().chain([flip_case]) {
        let mut state = opened();
        let before = state.sync_term();
        let name = format!("{change:?}");
        state.apply(change);
        assert_eq!(
            state.sync_term().wrapping_add(term(&old)),
            before.wrapping_add(term(&new)),
            "{name}"
        );
    }
}
