use super::super::{
    GpuContext, GpuMemoryAllocation, GpuMemoryShare, GpuOpen, GpuRegions, GpuTile, GpuZcull,
};
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{GPU_MEMORY_ALLOCATE, GPU_OPEN};
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's `sys_rsx_memory_free`
/// [OFW-4.93 lv2_kernel a:0x80000000000EA224].
const KERNEL_SC: u64 = 0x8000_0000_000E_A224;

/// The handles of the slots 0 to 2 [OFW-4.93 lv1 a:0x21238C-0x2123A0].
const HANDLES: [u64; 3] = [0x5A5A_5A5A, 0x5A5A_5A5B, 0x5A5A_5A58];

const TILE: GpuTile = GpuTile {
    region: 1,
    limit: 2,
    pitch: 3,
    format: 4,
};

const CLEARED: GpuTile = GpuTile {
    region: 0,
    limit: 0,
    pitch: 0,
    format: 0,
};

const ZCULL: GpuZcull = GpuZcull {
    region: 1,
    size: 2,
    start: 3,
    base: 4,
    offset: 5,
    status: [6, 7],
};

const CLEARED_ZCULL: GpuZcull = GpuZcull {
    region: 0,
    size: 0,
    start: 0,
    base: 0,
    offset: 0,
    status: [0, 0],
};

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
    request(GPU_MEMORY_FREE, inputs)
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

/// An open with a FIFO pause count of `pauses`, where the allocation in
/// slot n of `slots` holds the tile regions 2n and 2n + 1 and the zcull
/// region n + 1.
fn opened(pauses: u32, slots: &[u32]) -> GpuState {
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
    for &slot in slots {
        let mut shares = [GpuMemoryShare::default(); 5];
        shares[3] = GpuMemoryShare {
            amount: 2,
            first: 2 * slot,
            units: 2,
        };
        shares[4] = GpuMemoryShare {
            amount: 1,
            first: slot + 1,
            units: 1,
        };
        let allocation = GpuMemoryAllocation {
            lpar_address: 0,
            shares,
        };
        state.apply(GpuChange::MemoryAllocated { slot, allocation });
    }
    state
}

/// Tile regions and zcull regions, by index.
type Regions = (Vec<(u32, GpuTile)>, Vec<(u32, GpuZcull)>);

fn with_regions(mut state: GpuState, (tiles, zculls): &Regions) -> GpuState {
    for &(index, tile) in tiles {
        state.apply(GpuChange::TileSet { index, tile });
    }
    for &(index, zcull) in zculls {
        state.apply(GpuChange::ZcullSet { index, zcull });
    }
    state
}

/// - [OFW-4.93 lv1 a:0x20F3D0] reads the low word of r3.
/// - [OFW-4.93 lv1 a:0x2127F4-0x212870] clears each held tile region.
/// - [OFW-4.93 lv1 a:0x21292C-0x212A18] clears each held zcull region.
/// - [OFW-4.93 lv1 a:0x21B714-0x21B734] keeps a pause count of 0.
#[test]
fn a_free_removes_the_allocation_and_clears_its_tile_and_zcull_regions() {
    let set = (
        vec![(0, TILE), (1, TILE), (2, TILE)],
        vec![(0, ZCULL), (1, ZCULL), (2, ZCULL)],
    );
    let first_cleared = (
        vec![(0, CLEARED), (1, CLEARED), (2, TILE)],
        vec![(0, ZCULL), (1, CLEARED_ZCULL), (2, ZCULL)],
    );
    let second_cleared = (
        vec![(0, TILE), (1, TILE), (2, CLEARED), (3, CLEARED)],
        vec![(0, ZCULL), (1, ZCULL), (2, CLEARED_ZCULL)],
    );
    let cases = [
        (0, HANDLES[0], with_regions(opened(0, &[1]), &first_cleared)),
        (7, HANDLES[0], with_regions(opened(7, &[1]), &first_cleared)),
        (
            u32::MAX,
            HANDLES[0],
            with_regions(opened(0, &[1]), &first_cleared),
        ),
        (
            u32::MAX - 1,
            HANDLES[1] | 0xFFFF_FFFF_0000_0000,
            with_regions(opened(u32::MAX - 1, &[0]), &second_cleared),
        ),
    ];
    for (pauses, handle, left) in cases {
        let name = format!("{handle:#x} with {pauses} pauses");
        let mut state = with_regions(opened(pauses, &[0, 1]), &set);
        assert_eq!(run(&mut state, handle), 0, "{name}");
        assert_eq!(state, left, "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x20F3AC-0x20F3E4] finds no GPU object or allocation.
/// - [OFW-4.93 lv1 a:0x2134E4-0x213564] finds a context of the allocation.
#[test]
fn a_free_that_fails_changes_nothing() {
    const NO_ALLOCATION: u64 = 0xFFFF_FFEF;
    const IN_USE: u64 = 0xFFFF_FFF7;
    let used = || {
        let mut state = opened(3, &[0, 1]);
        let context = GpuContext {
            memory_slot: 1,
            system_mode: 0,
        };
        state.apply(GpuChange::ContextAllocated { slot: 0, context });
        state
    };
    let cases = [
        ("a context on the allocation", used(), HANDLES[1], IN_USE),
        ("a free slot", used(), HANDLES[2], NO_ALLOCATION),
        (
            "a handle past the last slot",
            used(),
            HANDLES[0] ^ 16,
            NO_ALLOCATION,
        ),
        ("a slot number", used(), 0, NO_ALLOCATION),
        (
            "no GPU open",
            GpuState::default(),
            HANDLES[0],
            NO_ALLOCATION,
        ),
    ];
    for (name, before, handle, r3) in cases {
        let mut state = before.clone();
        assert_eq!(run(&mut state, handle), r3, "{name}");
        assert_eq!(state, before, "{name}");
    }
    let mut state = used();
    assert_eq!(run(&mut state, HANDLES[0]), 0);
}

#[test]
fn an_unread_firmware_is_refused_by_name() {
    for firmware in [None, Some("4.92")] {
        assert_eq!(
            free(&free_request(HANDLES[0]), firmware, &opened(0, &[0])),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_MEMORY_FREE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled("a gpu_memory_free at a firmware whose lv1 handler is not read"),
            }),
            "{firmware:?}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x212A34-0x212B94] gives each share back.
#[test]
fn the_dispatch_gives_freed_memory_to_the_next_allocation() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.dispatch(&request(GPU_OPEN, [0; 8]));
    let allocation = request(
        GPU_MEMORY_ALLOCATE,
        [0x0F90_0000, 0x8_0000, 0x30_0000, 15, 8, 0, 0, 0],
    );
    let held = |hv: &Hypervisor| hv.groups().gpu().memory_allocations().clone();
    hv.dispatch(&allocation);
    let first = held(&hv);
    assert_eq!(first.len(), 1);
    hv.dispatch(&free_request(HANDLES[0]));
    assert!(held(&hv).is_empty());
    hv.dispatch(&allocation);
    assert_eq!(held(&hv), first);
}
