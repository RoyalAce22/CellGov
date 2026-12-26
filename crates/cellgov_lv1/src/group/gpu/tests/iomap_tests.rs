use super::super::GpuContext;
use super::*;
use crate::answer::HypercallRefusal;
use crate::MemoryRegion;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::gpu::gpu_context_handle;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's map loop
/// [OFW-4.93 lv2_kernel a:0x80000000000EC30C].
const KERNEL_SC: u64 = 0x8000_0000_000E_C30C;

/// A region of 4 MB with pages of 1 MB.
const LARGE_PAGES: u64 = 0x5000_0010_0000;

/// A region of 1 MB with pages of 64 KB, just past the other region.
const SMALL_PAGES: u64 = LARGE_PAGES + 0x40_0000;

/// The flags of the 4.93 kernel's unmap calls
/// [OFW-4.93 lv2_kernel a:0x80000000000EB31C-0x80000000000EB334].
pub(super) const KERNEL_CLEAR: u64 = 0x2000_0000_0000_0000;

const READ_ONLY: u64 = 0x4000_0000_0000_0000;

const DEFAULT: u64 = 0xE000_0000_0000_0000;

pub(super) fn request(number: u64, given: [u64; 5]) -> HypercallRequest {
    let mut inputs = [0; 8];
    inputs[..5].copy_from_slice(&given);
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

fn memory() -> MemoryState {
    let mut memory = MemoryState::default();
    for (counter, lpar_address, size, page_size_exp) in [
        (1, LARGE_PAGES, 0x40_0000, 20),
        (2, SMALL_PAGES, 0x10_0000, 16),
    ] {
        memory.create(MemoryRegion {
            lpar_address,
            size,
            page_size_exp,
            unit_id: 0,
            counter,
        });
    }
    memory
}

/// The state whose context slots hold the system modes `modes`, made in
/// slot order.
fn contexts(modes: &[u64]) -> GpuState {
    let mut state = GpuState::default();
    for (slot, &system_mode) in (0..).zip(modes) {
        state.apply(GpuChange::ContextAllocated {
            slot,
            context: GpuContext {
                memory_slot: 0,
                system_mode,
            },
        });
    }
    state
}

/// Runs the call, checks that r4 to r10 are 0 and applies the changes.
/// The result is r3.
fn run(state: &mut GpuState, given: [u64; 5]) -> u64 {
    let call = request(GPU_CONTEXT_IOMAP, given);
    let disposition = iomap(&call, Some("4.93"), state, &memory());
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

/// Each mapped page as its segment, its index, its memory and its flags.
/// Each entry has the I/O id 1 [OFW-4.93 lv1 a:0x213A4C].
fn mapped(state: &GpuState) -> Vec<(u64, u64, u64, u64)> {
    state
        .io_page_table()
        .iter()
        .map(|(&page, entry)| {
            assert_eq!((entry.page, entry.io_id), (page, 1));
            (page.segment, page.page, entry.lpar_address, entry.flags)
        })
        .collect()
}

/// [OFW-4.93 lv1 a:0x213A24-0x213A6C] writes one entry for each page;
/// [OFW-4.93 lv1 a:0x213AA4-0x213AA8] gives the default flags.
#[test]
fn a_call_maps_each_page_of_its_range_in_the_window_of_its_context() {
    let first = gpu_context_handle(0);
    let second = gpu_context_handle(1);
    #[rustfmt::skip]
    let cases = [
        (
            "two pages with the default flags",
            [0x820, 0x200], [first, 0x10_0000, LARGE_PAGES, 0x20_0000, 0],
            vec![(8, 1, LARGE_PAGES, DEFAULT), (8, 2, LARGE_PAGES + 0x10_0000, DEFAULT)],
        ),
        (
            "the last page of the second context's window",
            [0x820, 0x200], [second, 0xFF0_0000, LARGE_PAGES + 0x30_0000, 0x10_0000, READ_ONLY],
            vec![(9, 255, LARGE_PAGES + 0x30_0000, READ_ONLY)],
        ),
        (
            "a handle with a high word",
            [0x820, 0x200], [second | 1 << 32, 0, LARGE_PAGES, 0x10_0000, 0],
            vec![(9, 0, LARGE_PAGES, DEFAULT)],
        ),
        (
            "pages of 64 KB, in memory with pages of 64 KB",
            [0x820, 0x2], [second, 0x1_0000, SMALL_PAGES + 0x2_0000, 0x2_0000, 0],
            vec![(9, 1, SMALL_PAGES + 0x2_0000, DEFAULT), (9, 2, SMALL_PAGES + 0x3_0000, DEFAULT)],
        ),
        (
            "both segments of a window of 512 MB",
            [0x820, 0x400], [second, 0xFF0_0000, LARGE_PAGES, 0x20_0000, 0],
            vec![(10, 255, LARGE_PAGES, DEFAULT), (11, 0, LARGE_PAGES + 0x10_0000, DEFAULT)],
        ),
        (
            "no page at the end of the window",
            [0x820, 0x200], [first, 0x1000_0000, 0, 0, 1],
            vec![],
        ),
    ];
    for (name, modes, given, expected) in cases {
        let mut state = contexts(&modes);
        assert_eq!(run(&mut state, given), 0, "{name}");
        assert_eq!(mapped(&state), expected, "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x2D6474] leaves the page with no entry.
/// - [OFW-4.93 lv1 a:0x2D62C8-0x2D62D4] looks for a region only with a page protection bit.
#[test]
fn flags_with_no_page_protection_bit_clear_the_mapping() {
    let mut state = contexts(&[0x820]);
    let handle = gpu_context_handle(0);
    run(&mut state, [handle, 0, LARGE_PAGES, 0x20_0000, 0]);
    for offset in [0, 0x50_0000] {
        let clear = [handle, offset, 0, 0x10_0000, KERNEL_CLEAR];
        assert_eq!(run(&mut state, clear), 0, "{offset:#x}");
        assert_eq!(
            mapped(&state),
            [(8, 1, LARGE_PAGES + 0x10_0000, DEFAULT)],
            "{offset:#x}"
        );
    }
    // The address of the second page wraps to 0.
    let wraps = [
        handle,
        0x10_0000,
        0u64.wrapping_sub(0x10_0000),
        0x20_0000,
        KERNEL_CLEAR,
    ];
    assert_eq!(run(&mut state, wraps), 0);
    assert_eq!(mapped(&state), []);
}

/// [OFW-4.93 lv1 a:0x20D33C-0x20D374] finds the context;
/// [OFW-4.93 lv1 a:0x2139D0-0x213A0C] checks the range;
/// [OFW-4.93 lv1 a:0x213A68-0x213A8C] stops at a page that lv1 refuses.
#[test]
fn each_failed_check_gives_illegal_parameter_and_keeps_the_mappings() {
    let handle = gpu_context_handle(0);
    let page = 0x10_0000u64;
    #[rustfmt::skip]
    let cases = [
        ("a free slot", [gpu_context_handle(1), 0, LARGE_PAGES, page, 0]),
        ("a memory handle", [0x5A5A_5A5A, 0, LARGE_PAGES, page, 0]),
        ("an offset inside a page", [handle, 0x1_0000, LARGE_PAGES, page, 0]),
        ("an address inside a page", [handle, 0, LARGE_PAGES + 0x1_0000, page, 0]),
        ("an address inside a page, with no page", [handle, 0, LARGE_PAGES + 0x1_0000, 0, 0]),
        ("a size of part of a page", [handle, 0, LARGE_PAGES, 0x1_0000, 0]),
        ("an offset and an address inside a page by the same bytes, with no page", [handle, 0x1_0000, LARGE_PAGES + 0x1_0000, 0, 0]),
        ("an offset and a size of part of a page by the same bytes", [handle, 0x1_0000, LARGE_PAGES, 0x1_0000, 0]),
        ("a range past the window", [handle, 0xFF0_0000, LARGE_PAGES, 2 * page, 0]),
        ("an offset past the window", [handle, 0x1000_0000, LARGE_PAGES, page, 0]),
        ("a range that wraps to a sum past the window", [handle, page.wrapping_neg(), LARGE_PAGES, page.wrapping_neg(), 0]),
        ("a flag that no IOPTE takes", [handle, 0, LARGE_PAGES, page, DEFAULT | 1]),
        ("memory with pages of 64 KB", [handle, 0, SMALL_PAGES, page, 0]),
    ];
    for (name, given) in cases {
        let mut state = contexts(&[0x820]);
        run(&mut state, [handle, 0, LARGE_PAGES, page, READ_ONLY]);
        let before = state.clone();
        assert_eq!(run(&mut state, given), GPU_CONTEXT_IOMAP_R3, "{name}");
        assert_eq!(state, before, "{name}");
    }
}

/// [OFW-4.93 lv1 a:0x213A64-0x213A8C] undoes no page before the failure.
#[test]
fn a_call_that_fails_at_its_second_page_keeps_its_first_page() {
    let mut state = contexts(&[0x820]);
    let last_large = LARGE_PAGES + 0x30_0000;
    let given = [gpu_context_handle(0), 0, last_large, 0x20_0000, 0];
    assert_eq!(run(&mut state, given), GPU_CONTEXT_IOMAP_R3);
    assert_eq!(mapped(&state), [(8, 0, last_large, DEFAULT)]);
}

/// [OFW-4.93 lv1 a:0x2DA0E4-0x2DA0F4] replaces the old segment.
#[test]
fn a_later_context_takes_segment_9_from_the_first_with_its_own_page_size() {
    let handle = gpu_context_handle(0);
    let mut state = contexts(&[0x400]);
    run(&mut state, [handle, 0xFF0_0000, LARGE_PAGES, 0x20_0000, 0]);
    state.apply(GpuChange::ContextAllocated {
        slot: 1,
        context: GpuContext {
            memory_slot: 0,
            system_mode: 0x2,
        },
    });
    let kept = (8, 255, LARGE_PAGES, DEFAULT);
    assert_eq!(mapped(&state), [kept]);
    let again = [handle, 0x1010_0000, LARGE_PAGES, 0x10_0000, 0];
    assert_eq!(run(&mut state, again), 0);
    assert_eq!(mapped(&state), [kept, (9, 16, LARGE_PAGES, DEFAULT)]);

    let mut state = contexts(&[0x402, 0]);
    let inside = [handle, 0x1001_0000, LARGE_PAGES + 0x1_0000, 0x1_0000, 0];
    assert_eq!(run(&mut state, inside), GPU_CONTEXT_IOMAP_R3);
    assert_eq!(mapped(&state), []);
}

#[test]
fn a_call_that_no_lv1_read_covers_is_refused_by_name() {
    let handle = gpu_context_handle(0);
    let one = [handle, 0, LARGE_PAGES, 0x10_0000, 0];
    let wrapped = [
        handle,
        0x10_0000,
        LARGE_PAGES,
        0u64.wrapping_sub(0x10_0000),
        0,
    ];
    let past = [handle, 0, LARGE_PAGES + 0x30_0000, 0x30_0000, 0];
    let below = [handle, 0, LARGE_PAGES - 0x10_0000, 0x10_0000, 0];
    let mut only_large = MemoryState::default();
    only_large.create(memory().regions()[0]);
    let cases = [
        (one, None, UNREAD_FIRMWARE),
        (one, Some("4.92"), UNREAD_FIRMWARE),
        (wrapped, Some("4.93"), WRAPPED_RANGE),
        (past, Some("4.93"), OTHER_MEMORY),
        (below, Some("4.93"), OTHER_MEMORY),
    ];
    for (given, firmware, refusal) in cases {
        let call = request(GPU_CONTEXT_IOMAP, given);
        assert_eq!(
            iomap(&call, firmware, &contexts(&[0x820]), &only_large),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_CONTEXT_IOMAP,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what: refusal.what,
            }),
            "{given:x?} {firmware:?}"
        );
    }
}
