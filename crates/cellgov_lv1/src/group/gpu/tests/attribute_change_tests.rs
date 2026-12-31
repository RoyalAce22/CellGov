use super::*;

/// Each change of a part that a state with no GPU open does not hold.
fn changes_with_no_open() -> [GpuChange; 13] {
    let fifo = GpuFifoSetup {
        put: 1,
        get: 2,
        reference: 3,
    };
    let tile = GpuTile {
        region: 1,
        limit: 2,
        pitch: 3,
        format: 4,
    };
    [
        GpuChange::DeviceUnmapped { device: 8 },
        GpuChange::DisplaySet(GpuDisplay::default()),
        GpuChange::MemoryFreed { slot: 0 },
        GpuChange::ContextFreed { slot: 0 },
        GpuChange::FifoSetUp { slot: 0, fifo },
        GpuChange::FlipStatusSet {
            slot: 0,
            index: 0,
            word: 1,
        },
        GpuChange::DisplayBufferSet {
            slot: 0,
            id: 0,
            buffer: None,
        },
        GpuChange::InterruptCausesSet { slot: 0, causes: 1 },
        GpuChange::FifoPausesSet(1),
        GpuChange::FlipModeSet { head: 0, mode: 1 },
        GpuChange::CursorSet {
            head: 0,
            cursor: GpuCursor::default(),
        },
        GpuChange::TileSet { index: 0, tile },
        GpuChange::ZcullSet {
            index: 0,
            zcull: GpuZcull::default(),
        },
    ]
}

/// Each change with an index past the last, for an open with a context in
/// slot 0.
fn changes_past_the_last_index() -> [GpuChange; 4] {
    [
        GpuChange::FlipStatusSet {
            slot: 0,
            index: 8,
            word: 1,
        },
        GpuChange::DisplayBufferSet {
            slot: 0,
            id: 8,
            buffer: None,
        },
        GpuChange::FlipModeSet { head: 2, mode: 1 },
        GpuChange::CursorSet {
            head: 2,
            cursor: GpuCursor::default(),
        },
    ]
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
        slot: 0,
        context: GpuContext {
            memory_slot: 0,
            system_mode: 0,
        },
    });
    state
}

/// Each change that names a part that its state does not hold, with the
/// state.
fn cases() -> Vec<(GpuState, GpuChange)> {
    let no_open = changes_with_no_open().map(|change| (GpuState::default(), change));
    let past = changes_past_the_last_index().map(|change| (opened(), change));
    no_open.into_iter().chain(past).collect()
}

#[cfg(not(debug_assertions))]
#[test]
fn a_release_build_drops_a_change_of_a_part_that_the_state_does_not_hold() {
    for (mut state, change) in cases() {
        let before = state.clone();
        let name = format!("{change:?}");
        state.apply(change);
        assert_eq!(state, before, "{name}");
    }
}

#[cfg(debug_assertions)]
#[test]
fn a_change_of_a_part_that_the_state_does_not_hold_fails_a_debug_assertion() {
    for (mut state, change) in cases() {
        let name = format!("{change:?}");
        let applied =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| state.apply(change)));
        let payload = applied.expect_err(&name);
        let message = payload.downcast_ref::<&str>().expect("a literal message");
        assert!(
            [
                "a change of a part that the state does not hold",
                "a tile region with no GPU open",
                "a zcull region with no GPU open",
                "an unmap of a device that the state does not hold",
                "a free of memory that the state does not hold",
                "a free of a context that the state does not hold",
            ]
            .contains(message),
            "{name}: {message}"
        );
    }
}
