use super::super::{GpuOpen, GpuRegions};
use super::*;
use crate::answer::{unmodelled, HypercallRefusal};
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::GPU_OPEN;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's `sys_rsx_memory_allocate`
/// [OFW-4.93 lv2_kernel a:0x80000000000EA2E0].
const KERNEL_SC: u64 = 0x8000_0000_000E_A2E0;

const LOCAL_MEMORY: u64 = 0x7000_2000_0000;

/// The r3 to r7 of a libgcm game's allocation: 249 MB, and all of each
/// other resource.
const LIBGCM_AMOUNTS: [u64; 5] = [0x0F90_0000, 0x8_0000, 0x30_0000, 15, 8];

fn request(number: u64, amounts: [u64; 5]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..5].copy_from_slice(&amounts);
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

pub(super) fn opened() -> GpuState {
    let mut state = GpuState::default();
    state.apply(GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: LOCAL_MEMORY,
            lv1_area: 0,
            kept_area: 0,
            register_area: 0,
        },
    });
    state
}

/// Runs the call and applies its changes. The result is r3 to r5, after a
/// check that r6 to r10 are 0.
pub(super) fn run(state: &mut GpuState, amounts: [u64; 5]) -> (u64, u64, u64) {
    let disposition = allocate(&request(GPU_MEMORY_ALLOCATE, amounts), Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {disposition:?}");
    };
    let outputs = answer.outputs().expect("a table answer");
    assert_eq!(outputs[2..], [0; 5]);
    // No source gives the first bytes of the memory.
    let bytes = unmodelled("the first bytes of the GPU's local memory");
    assert_eq!(answer.assumed, (answer.r3 == 0).then_some(bytes));
    for change in answer.changes {
        let crate::StateChange::Gpu(change) = change else {
            panic!("not a GPU change: {change:?}");
        };
        state.apply(*change);
    }
    (answer.r3, outputs[0], outputs[1])
}

pub(super) const FAILED: (u64, u64, u64) = (GPU_MEMORY_ALLOCATE_R3, 0, 0);

fn first_units(state: &GpuState, slot: u32) -> [u32; 5] {
    state.memory_allocations()[&slot]
        .shares
        .map(|share| share.first)
}

/// [OFW-4.93 lv1 a:0x20EF98-0x20EFB0] puts the handle in r4 and the
/// address in r5.
#[test]
fn a_games_allocation_gets_the_first_handle_and_the_start_of_the_local_memory() {
    let mut state = opened();
    assert_eq!(
        run(&mut state, LIBGCM_AMOUNTS),
        (0, 0x5A5A_5A5A, LOCAL_MEMORY)
    );
    let held = state.memory_allocations()[&0];
    assert_eq!(held.lpar_address, LOCAL_MEMORY);
    assert_eq!(held.shares.map(|share| share.amount), LIBGCM_AMOUNTS);
    assert_eq!(held.shares.map(|share| share.units), [249, 512, 768, 15, 8]);
}

/// [OFW-4.93 lv1 a:0x217584-0x2175F0] takes the first free run of each
/// resource.
#[test]
fn a_second_allocation_starts_past_the_first() {
    let mut state = opened();
    run(&mut state, [0x20_0000, 0x800, 0x3000, 1, 4]);
    assert_eq!(
        run(&mut state, [0x10_0000, 0x400, 0x1000, 2, 4]),
        (0, 0x5A5A_5A5B, LOCAL_MEMORY + 0x20_0000)
    );
    assert_eq!(first_units(&state, 1), [2, 2, 3, 1, 4]);
}

/// [OFW-4.93 lv1 a:0x217574-0x2175F0] takes the first run of clear bits;
/// [OFW-4.93 lv1 a:0x21757C] gives the unit 0 to a request for no unit.
#[test]
fn an_allocation_takes_the_first_gap_that_is_long_enough() {
    let share = |first, units| GpuMemoryShare {
        amount: u64::from(units),
        first,
        units,
    };
    let taken = [share(6, 2), share(0, 1), share(0, 0), share(3, 1)];
    let cases = [
        (0, Some(0)),
        (1, Some(1)),
        (2, Some(1)),
        (3, Some(8)),
        (4, Some(8)),
        (5, None),
        (u32::MAX, None),
    ];
    for (wanted, first) in cases {
        assert_eq!(
            first_free_run(12, wanted, taken.into_iter()),
            first,
            "{wanted}"
        );
    }
}

/// [OFW-4.93 lv1 a:0x20EF44-0x20EF4C] gives the size of the local memory
/// less 2 MB.
#[test]
fn a_size_of_0_allocates_all_of_the_local_memory() {
    let mut state = opened();
    assert_eq!(run(&mut state, [0; 5]), (0, 0x5A5A_5A5A, LOCAL_MEMORY));
    let share = state.memory_allocations()[&0].shares[0];
    assert_eq!((share.amount, share.units), (0x0FE0_0000, 254));
    assert_eq!(run(&mut state, [0x10_0000, 0, 0, 0, 0]), FAILED);
}

/// [OFW-4.93 lv1 a:0x20EEEC-0x20EEF8] checks the GPU object;
/// [OFW-4.93 lv1 a:0x212250-0x212260] checks the size;
/// [OFW-4.93 lv1 a:0x2122F0-0x212308] checks each resource.
#[test]
fn a_failed_allocation_gets_illegal_parameter_and_takes_nothing() {
    #[rustfmt::skip]
    let cases = [
        ("no GPU open", GpuState::default(), LIBGCM_AMOUNTS),
        ("r3 above the local memory", opened(), [0x0FF0_0000, 0, 0, 0, 0]),
        ("r3 below 1 MB", opened(), [0x8_0000, 0, 0, 0, 0]),
        ("r3 not a multiple of 1 MB", opened(), [0x10_0001, 0, 0, 0, 0]),
        ("r4 past its units", opened(), [0x10_0000, 0x8_0400, 0, 0, 0]),
        ("r5 past its units", opened(), [0x10_0000, 0, 0x30_1000, 0, 0]),
        ("r6 past its units", opened(), [0x10_0000, 0, 0, 16, 0]),
        ("r7 past its units", opened(), [0x10_0000, 0, 0, 0, 9]),
    ];
    for (name, before, amounts) in cases {
        let mut state = before.clone();
        assert_eq!(run(&mut state, amounts), FAILED, "{name}");
        assert_eq!(state, before, "{name}");
    }
}

/// [OFW-4.93 lv1 a:0x212188-0x212200] walks 16 slots.
#[test]
fn a_seventeenth_allocation_fails() {
    let mut state = opened();
    for slot in 0..16u64 {
        assert_eq!(
            run(&mut state, [0x10_0000, 0, 0, 0, 0]),
            (0, 0x5A5A_5A5A ^ slot, LOCAL_MEMORY + slot * 0x10_0000)
        );
    }
    assert_eq!(run(&mut state, [0x10_0000, 0, 0, 0, 0]), FAILED);
}

#[test]
fn an_unread_firmware_is_refused_by_name() {
    for firmware in [None, Some("4.92"), Some("3.70")] {
        assert_eq!(
            allocate(
                &request(GPU_MEMORY_ALLOCATE, LIBGCM_AMOUNTS),
                firmware,
                &opened()
            ),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_MEMORY_ALLOCATE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: unmodelled(
                    "a gpu_memory_allocate at a firmware whose lv1 handler is not read"
                ),
            }),
            "{firmware:?}"
        );
    }
}

#[test]
fn the_dispatch_keeps_the_allocation_that_follows_an_open() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    hv.dispatch(&request(GPU_OPEN, [0; 5]));
    let opened = hv.sync_term();
    hv.dispatch(&request(GPU_MEMORY_ALLOCATE, LIBGCM_AMOUNTS));
    let held: Vec<_> = hv
        .groups()
        .gpu()
        .memory_allocations()
        .iter()
        .map(|(&slot, allocation)| (slot, allocation.lpar_address))
        .collect();
    assert_eq!(held, [(0, LOCAL_MEMORY)]);
    assert_ne!(hv.sync_term(), opened);
}
