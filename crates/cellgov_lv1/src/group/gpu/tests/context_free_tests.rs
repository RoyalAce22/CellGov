use super::super::context;
use super::super::iomap::iomap;
use super::super::{GpuContext, GpuCursor, GpuOpen, GpuRegions, GpuTile};
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::group::device_bus::{IoPage, IoPageTableEntry};
use crate::group::memory::region::MemoryState;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{
    GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_IOMAP, GPU_MEMORY_ALLOCATE, GPU_OPEN,
};
use cellgov_ps3_abi::lv1::gpu::GPU_CONTEXT_IOMAP_R3;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's `gpu_context_free`
/// [OFW-4.93 lv2_kernel a:0x80000000000EB9C4].
const KERNEL_SC: u64 = 0x8000_0000_000E_B9C4;

/// The handles of the slots 0 to 2 [OFW-4.93 lv1 a:0x214EC8-0x214ED8].
const HANDLES: [u64; 3] = [0x5555_5555, 0x5555_5554, 0x5555_5557];

/// A system mode whose context has two I/O segments of 256 MB.
const TWO_SEGMENTS: u64 = 0x400;

fn request(number: u64, inputs: [u64; 8]) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

/// A free whose registers other than r3 hold no zero.
fn free_request(handle: u64) -> HypercallRequest {
    let mut inputs = [0xDEAD_BEEF; 8];
    inputs[0] = handle;
    request(GPU_CONTEXT_FREE, inputs)
}

/// Runs the call, applies its changes and gives r3, after a check that r4
/// to r10 are 0.
fn run(state: &mut GpuState, handle: u64) -> u64 {
    let disposition = free(&free_request(handle), Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    assert_eq!(answer.outputs(), Some([0; 7]));
    for change in answer.changes {
        let crate::StateChange::Gpu(change) = change else {
            panic!("not a GPU change: {change:?}");
        };
        state.apply(*change);
    }
    answer.r3
}

fn opened(pauses: u32) -> GpuState {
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
    state.apply(GpuChange::FifoPausesSet(pauses));
    state
}

fn allocate(state: &mut GpuState, slot: u32, system_mode: u64) {
    let context = GpuContext {
        memory_slot: 0,
        system_mode,
    };
    state.apply(GpuChange::ContextAllocated { slot, context });
}

/// Gives the context in slot `slot`, whose I/O segment is `segment`, a
/// mapped page and an interrupt cause.
fn fill(state: &mut GpuState, slot: u32, segment: u64) {
    state.apply(GpuChange::IoPageMapped(IoPageTableEntry {
        page: IoPage { segment, page: 3 },
        lpar_address: 0x5000_0010_0000,
        io_id: 1,
        flags: 0xE000_0000_0000_0000,
    }));
    state.apply(GpuChange::InterruptCausesSet { slot, causes: 5 });
}

const fn cursor(owner: Option<u32>, shown: bool) -> GpuCursor {
    GpuCursor {
        owner,
        offset: 0x20_0000,
        position: 0x0010_0020,
        format: 2,
        shown,
    }
}

fn with_shared(mut state: GpuState, cursors: [GpuCursor; 2]) -> GpuState {
    for (head, cursor) in (0..).zip(cursors) {
        state.apply(GpuChange::CursorSet { head, cursor });
    }
    let tile = GpuTile {
        region: 1,
        limit: 2,
        pitch: 3,
        format: 4,
    };
    state.apply(GpuChange::TileSet { index: 0, tile });
    state
}

/// - [OFW-4.93 lv1 a:0x210040-0x210048] compares the low word of r3.
/// - [OFW-4.93 lv1 a:0x2237FC-0x22384C] hides the context's cursors.
/// - [OFW-4.93 lv1 a:0x215328-0x215554] pauses and resumes in the destructor.
/// - [OFW-4.93 lv1 a:0x210204-0x210208] resumes the paused FIFO.
/// - [OFW-4.93 lv1 a:0x21B714-0x21B734] keeps a pause count of 0.
#[test]
fn a_free_removes_what_the_context_holds_and_keeps_the_rest() {
    let filled = |pauses, slots: &[u32], cursors| {
        let mut state = opened(pauses);
        for &slot in slots {
            allocate(&mut state, slot, 0x820);
            fill(&mut state, slot, u64::from(slot) + 8);
        }
        with_shared(state, cursors)
    };
    let owned = [cursor(Some(0), true), cursor(Some(1), true)];
    let first_freed = [cursor(None, false), cursor(Some(1), true)];
    let second_freed = [cursor(Some(0), true), cursor(None, false)];
    let cases = [
        (HANDLES[0], 0, filled(0, &[1], first_freed)),
        (HANDLES[0], 2, filled(2, &[1], first_freed)),
        (
            HANDLES[0],
            u32::MAX - 2,
            filled(u32::MAX - 2, &[1], first_freed),
        ),
        (HANDLES[0], u32::MAX - 1, filled(0, &[1], first_freed)),
        (HANDLES[0], u32::MAX, filled(0, &[1], first_freed)),
        (
            HANDLES[1] | 0xFFFF_FFFF_0000_0000,
            2,
            filled(2, &[0], second_freed),
        ),
    ];
    for (handle, pauses, left) in cases {
        let mut state = filled(pauses, &[0, 1], owned);
        let name = format!("{handle:#x} with {pauses} pauses");
        assert_eq!(run(&mut state, handle), 0, "{name}");
        assert_eq!(state, left, "{name}");
    }
}

/// [OFW-4.93 lv1 a:0x215A38-0x215A68] releases the second segment only
/// after the release of the first one.
/// [OFW-4.93 lv1 a:0x2D8980-0x2D8A48] finds a segment by its index alone.
#[test]
fn a_free_releases_the_segments_that_its_indexes_hold() {
    // Slot 0 with two segments has the segments 8 and 9, and slot 1 has 10
    // and 11. With one segment, slot 1 has 9 and slot 2 has 10.
    type Case = (
        &'static str,
        &'static [(u32, u64)],
        &'static [usize],
        &'static [u64],
    );
    const CASES: &[Case] = &[
        ("both segments", &[(1, TWO_SEGMENTS)], &[1], &[]),
        (
            "a segment of another context",
            &[(0, TWO_SEGMENTS), (1, 0)],
            &[0],
            &[],
        ),
        (
            "a shared second segment",
            &[(0, TWO_SEGMENTS), (1, 0)],
            &[1],
            &[8],
        ),
        (
            "a second segment that is gone",
            &[(0, TWO_SEGMENTS), (1, 0)],
            &[1, 0],
            &[],
        ),
        (
            "a first segment that is gone",
            &[(1, TWO_SEGMENTS), (2, 0)],
            &[2, 1],
            &[11],
        ),
    ];
    for &(name, contexts, freed, left) in CASES {
        let mut state = opened(0);
        for &(slot, mode) in contexts {
            allocate(&mut state, slot, mode);
        }
        for &slot in freed {
            assert_eq!(run(&mut state, HANDLES[slot]), 0, "{name}");
        }
        let segments: Vec<_> = state.io_segments().keys().copied().collect();
        assert_eq!(segments, left, "{name}");
    }
}

/// [OFW-4.93 lv1 a:0x2D8184-0x2D818C] refuses a page of a segment that is gone.
#[test]
fn a_context_cannot_map_a_page_in_a_segment_that_another_free_released() {
    /// Page flags that clear a mapping, so the call names no memory.
    const CLEAR: u64 = 0x2000_0000_0000_0000;
    let mut state = opened(0);
    allocate(&mut state, 0, TWO_SEGMENTS);
    allocate(&mut state, 1, 0);
    run(&mut state, HANDLES[1]);
    for (offset, r3) in [(0, 0), (0x1000_0000, GPU_CONTEXT_IOMAP_R3)] {
        let inputs = [HANDLES[0], offset, 0, 0x10_0000, CLEAR, 0, 0, 0];
        let call = request(GPU_CONTEXT_IOMAP, inputs);
        let disposition = iomap(&call, Some("4.93"), &state, &MemoryState::default());
        let HypercallDisposition::Answered(answer) = disposition else {
            panic!("not answered: {disposition:?}");
        };
        assert_eq!(answer.r3, r3, "{offset:#x}");
    }
}

/// - [OFW-4.93 lv1 a:0x20FFCC-0x20FFD0] pauses the FIFO before the search.
/// - [OFW-4.93 lv1 a:0x21005C-0x210068] fails the call with no resume.
#[test]
fn a_handle_of_no_context_gets_illegal_parameter_and_leaves_a_pause() {
    const REFUSED: u64 = 0xFFFF_FFEF;
    let with_context = |pauses| {
        let mut state = opened(pauses);
        allocate(&mut state, 0, 0);
        state
    };
    let cases = [
        (
            "no GPU open",
            GpuState::default(),
            HANDLES[0],
            GpuState::default(),
        ),
        ("a free slot", with_context(0), HANDLES[1], with_context(1)),
        ("a slot number", with_context(4), 0, with_context(5)),
        ("no context", opened(0), HANDLES[0], opened(1)),
    ];
    for (name, mut state, handle, left) in cases {
        assert_eq!(run(&mut state, handle), REFUSED, "{name}");
        assert_eq!(state, left, "{name}");
    }
}

#[test]
fn an_unread_firmware_is_refused_by_name() {
    let mut state = opened(0);
    allocate(&mut state, 0, 0);
    for firmware in [None, Some("4.92")] {
        assert_eq!(
            free(&free_request(HANDLES[0]), firmware, &state),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_CONTEXT_FREE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled("a gpu_context_free at a firmware whose lv1 handler is not read"),
            }),
            "{firmware:?}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x20F9E0-0x20FA18] gives a new context the first empty
/// slot.
#[test]
fn the_dispatch_frees_a_slot_that_the_next_context_takes() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.dispatch(&request(GPU_OPEN, [0; 8]));
    hv.dispatch(&request(
        GPU_MEMORY_ALLOCATE,
        [0x10_0000, 0, 0, 0, 0, 0, 0, 0],
    ));
    let allocation = request(GPU_CONTEXT_ALLOCATE, [0x5A5A_5A5A, 0x820, 0, 0, 0, 0, 0, 0]);
    let slots =
        |hv: &Hypervisor| -> Vec<u32> { hv.groups().gpu().contexts().keys().copied().collect() };
    hv.dispatch(&allocation);
    hv.dispatch(&allocation);
    assert_eq!(slots(&hv), [0, 1]);
    hv.dispatch(&free_request(HANDLES[0]));
    assert_eq!(slots(&hv), [1]);
    // The dispatch refuses this call, because the free released an object id.
    let next = context::allocate(&allocation, Some("4.93"), hv.groups().gpu());
    let HypercallDisposition::Answered(answer) = next else {
        panic!("not answered: {next:?}");
    };
    let handle = answer.outputs().expect("a table answer")[0];
    assert_eq!((answer.r3, handle), (0, HANDLES[0]));
}
