use super::super::{GpuContextControl, GpuMemoryAllocation, GpuOpen, GpuRegions};
use super::*;
use crate::answer::HypercallRefusal;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::GPU_OPEN;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's handler of LV2 syscall 674
/// [OFW-4.93 lv2_kernel a:0x80000000000E9E38].
const KERNEL_SC: u64 = 0x8000_0000_000E_9E38;

/// The memory of the second context: 4 MB from 2 MB of the local memory,
/// with the tile regions 3 to 6.
const MEMORY_START: u32 = 0x20_0000;
const MEMORY_SIZE: u64 = 0x40_0000;
const TILES: GpuMemoryShare = GpuMemoryShare {
    amount: 4,
    first: 3,
    units: 4,
};

/// The handle of the second context, whose I/O window is at 0x90000000.
pub(super) const SECOND: u64 = gpu_context_handle(1);

fn request(inputs: [u64; 6]) -> HypercallRequest {
    let mut registers = [0; 8];
    registers[..6].copy_from_slice(&inputs);
    HypercallRequest {
        unit: UnitId::new(1),
        number: GPU_CONTEXT_ATTRIBUTE,
        inputs: registers,
        pc: KERNEL_SC,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(49_263),
        time_base: 0,
    }
}

/// An open with two contexts. The first context uses the first 2 MB of the
/// local memory and no other resource. The second has these resources:
/// - the compression tags 20 to 147;
/// - 0x3000 bytes of the zcull memory from 0x2000;
/// - the zcull regions 5 and 6.
pub(super) fn two_contexts() -> GpuState {
    let mut state = GpuState::default();
    state.apply(GpuChange::Opened {
        open: GpuOpen { r3: 0 },
        regions: GpuRegions {
            local_memory: 0x7000_2000_0000,
            lv1_area: 0x4000_0003_0000,
            kept_area: 0x4800_0010_0000,
            register_area: 0x4400_000A_0000,
        },
    });
    let megabytes = |first, units| GpuMemoryShare {
        amount: u64::from(units) << 20,
        first,
        units,
    };
    let none = GpuMemoryShare::default();
    let tags = GpuMemoryShare {
        amount: 0x7F80,
        first: 5,
        units: 31,
    };
    let zcull_memory = GpuMemoryShare {
        amount: 0x3000,
        first: 2,
        units: 3,
    };
    let zculls = GpuMemoryShare {
        amount: 2,
        first: 5,
        units: 2,
    };
    for (slot, local, others) in [
        (0, megabytes(0, 2), [none; 4]),
        (1, megabytes(2, 4), [tags, zcull_memory, TILES, zculls]),
    ] {
        let [tags, zcull_memory, tiles, zculls] = others;
        state.apply(GpuChange::MemoryAllocated {
            slot,
            allocation: GpuMemoryAllocation {
                lpar_address: 0x7000_2000_0000 + (u64::from(local.first) << 20),
                shares: [local, tags, zcull_memory, tiles, zculls],
            },
        });
        state.apply(GpuChange::ContextAllocated {
            slot,
            context: GpuContext {
                memory_slot: slot,
                system_mode: 0x200,
            },
        });
    }
    state
}

/// The third context, in slot 2.
const THIRD: u64 = gpu_context_handle(2);

/// [`two_contexts`] and a third context, which has the memory of the
/// second.
fn three_contexts() -> GpuState {
    let mut state = two_contexts();
    state.apply(GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 1,
            system_mode: 0x200,
        },
    });
    state
}

/// Runs the call, checks that r4 to r10 are 0 and applies the changes.
/// The result is r3.
pub(super) fn run(state: &mut GpuState, inputs: [u64; 6]) -> u64 {
    let disposition = attribute(&request(inputs), Some("4.93"), state);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {inputs:x?} {disposition:?}");
    };
    assert_eq!(answer.outputs(), Some([0; 7]), "{inputs:x?}");
    let left_out = match inputs[1] {
        0x201 => Some("GPU register 0x400720"),
        // The bounds alone make no tile region.
        0x300 if inputs[4] != 0 => Some("the byte order of a tile region of the GPU"),
        _ => None,
    };
    let left_out = left_out.filter(|_| answer.r3 == 0);
    assert_eq!(
        answer.assumed,
        left_out.map(crate::answer::unmodelled),
        "{inputs:x?}"
    );
    for change in answer.changes {
        let crate::StateChange::Gpu(change) = change else {
            panic!("not a GPU change: {change:?}");
        };
        state.apply(*change);
    }
    answer.r3
}

/// Runs calls that lv1 takes.
fn run_all(state: &mut GpuState, calls: &[[u64; 6]]) {
    for &inputs in calls {
        assert_eq!(run(state, inputs), 0, "{inputs:x?}");
    }
}

pub(super) const fn words(high: u32, low: u32) -> u64 {
    (high as u64) << 32 | low as u64
}

/// The low word of r6 for a zcull region of `width` times `height` steps.
/// Each step takes 0x1000 bytes of the zcull memory
/// [OFW-4.93 lv1 a:0x2160E8-0x2160FC].
const fn zcull(width: u64, height: u64) -> u64 {
    width << 22 | height << 6
}

/// - [OFW-4.93 lv1 a:0x215474-0x2154C4] writes `PUT` at +0x40, `GET` at +0x44 and `REF` at +0x48.
/// - [OFW-4.93 lv1 a:0x210FDC-0x210FF8] merges a flip status word.
/// - [OFW-4.93 lv1 a:0x213D14-0x213D50] takes a display buffer at its limits.
/// - [OFW-4.93 lv1 a:0x213DE8-0x213E20] keeps the display buffer.
/// - [OFW-4.93 lv1 a:0x212DB0-0x212DB8] removes a display buffer.
#[test]
fn an_operation_on_a_context_changes_that_context_only() {
    let buffer = GpuDisplayBuffer {
        width: 1280,
        height: 720,
        pitch: 0x1400,
        offset: 0x1_0000,
    };
    let set = [
        SECOND,
        0x104,
        words(1, 7),
        words(1280, 720),
        words(0x1400, 0x1_0000),
        0,
    ];
    let mut status = [0; 8];
    status[7] = 0x8000_00F1;
    #[rustfmt::skip]
    let cases = [
        (
            "a FIFO set-up", 1, vec![[SECOND, 1, 0x1000, words(9, 0x2000), 0x3000, 5]],
            GpuContextControl {
                fifo: Some(GpuFifoSetup { put: 0x1000, get: 0x2000, reference: 0x3000 }),
                ..Default::default()
            },
        ),
        (
            "a flip status set, then cleared in part",
            1,
            vec![
                [SECOND, 0x10A, 7, 0, 0x8000_00FF, 0],
                [SECOND, 0x10A, 7, !0xF, words(7, 1), 0],
            ],
            GpuContextControl { flip_status: status, ..Default::default() },
        ),
        (
            "a display buffer in place of another",
            1,
            vec![[SECOND, 0x104, 7, words(16, 16), 0, 0], set],
            GpuContextControl {
                display_buffers: [None, None, None, None, None, None, None, Some(buffer)],
                ..Default::default()
            },
        ),
        (
            "the widest buffer, the highest one and one that ends 4 bytes before the end",
            1,
            vec![
                [SECOND, 0x104, 0, words(4096, 1), words(0, 0x3F_BFF0), 0],
                [SECOND, 0x104, 1, words(1, 4096), 0, 0],
                [SECOND, 0x104, 2, words(3, 1), words(0, 0x3F_FFF0), 0],
            ],
            GpuContextControl {
                display_buffers: [
                    Some(GpuDisplayBuffer { width: 4096, height: 1, pitch: 0, offset: 0x3F_BFF0 }),
                    Some(GpuDisplayBuffer { width: 1, height: 4096, pitch: 0, offset: 0 }),
                    Some(GpuDisplayBuffer { width: 3, height: 1, pitch: 0, offset: 0x3F_FFF0 }),
                    None, None, None, None, None,
                ],
                ..Default::default()
            },
        ),
        (
            "a display buffer that a call removes, and an id past the last",
            1,
            vec![set, [SECOND, 0x105, words(1, 7), 0, 0, 0], [SECOND, 0x105, 8, 0, 0, 0]],
            GpuContextControl::default(),
        ),
        (
            "each operation of a context with another's memory",
            2,
            vec![
                [THIRD, 1, 0x1000, 0x2000, 0x3000, 0],
                [THIRD, 0x10A, 7, 0, 0x8000_00F1, 0],
                [THIRD, 0x104, 7, words(1280, 720), words(0x1400, 0x1_0000), 0],
                [THIRD, 0x104, 0, words(16, 16), 0, 0],
                [THIRD, 0x105, 0, 0, 0, 0],
            ],
            GpuContextControl {
                fifo: Some(GpuFifoSetup { put: 0x1000, get: 0x2000, reference: 0x3000 }),
                flip_status: status,
                display_buffers: [None, None, None, None, None, None, None, Some(buffer)],
                ..Default::default()
            },
        ),
        (
            "a handle and an operation with high words",
            1,
            vec![[words(1, SECOND as u32), words(1, 0x10A), 7, 0, 0x8000_00F1, 0]],
            GpuContextControl { flip_status: status, ..Default::default() },
        ),
    ];
    for (name, slot, calls, expected) in cases {
        let mut state = three_contexts();
        let before = state.clone();
        run_all(&mut state, &calls);
        let mut controls = before.controls().clone();
        controls.insert(slot, expected);
        assert_eq!(state.controls(), &controls, "{name}");
        assert_eq!(state.device(), before.device(), "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x21B354-0x21B360] raises the count.
/// - [OFW-4.93 lv1 a:0x21B714-0x21B730] lowers a nonzero count.
/// - [OFW-4.93 lv1 a:0x223560-0x22356C] keeps the flip mode.
/// - [OFW-4.93 lv1 a:0x223230-0x2233D0] starts a cursor.
/// - [OFW-4.93 lv1 a:0x2243F0-0x22446C] sets the image of the cursor.
/// - [OFW-4.93 lv1 a:0x224474-0x2244B0] sets the position of the cursor.
/// - [OFW-4.93 lv1 a:0x223D28-0x223D78] shows and hides the cursor.
/// - [OFW-4.93 lv1 a:0x2112B8-0x2112D4] sets the register and returns 0.
/// - [OFW-4.93 lv1 a:0x2223AC-0x2223D4] returns 0 with no set-up.
#[test]
fn an_operation_on_the_shared_state_changes_the_pauses_or_one_head() {
    let head = |flip_mode, cursor| GpuHead { flip_mode, cursor };
    let set = GpuCursor {
        owner: Some(1),
        offset: MEMORY_START + 0x3F_C000,
        position: 0x0001_0000,
        format: 1,
        shown: false,
    };
    let image = [SECOND, 0x10B, 1, 2, 0x3F_C000, 0];
    let show = [0, 0x10C, 1, 1, 0, 0];
    let start = GpuCursor {
        owner: None,
        offset: MEMORY_START,
        ..set
    };
    let first = GpuHead::default();
    assert_eq!(first, head(2, GpuCursor { offset: 0, ..start }));
    let shared_image = [THIRD, 0x10B, 1, 2, 0x3F_C000, 0];
    let shared = GpuCursor {
        owner: Some(2),
        ..set
    };
    #[rustfmt::skip]
    let cases = [
        ("a resume with no pause", vec![[0, 3, 0, 0, 0, 0]], 0, [first; 2]),
        (
            "two pauses and a resume",
            vec![[0, 2, 0, 0, 0, 0], [SECOND, 2, 0, 0, 0, 0], [0, 3, 0, 0, 0, 0]],
            1, [first; 2],
        ),
        ("the operation with no effect", vec![[0, 0x100, 9, 9, 9, 9]], 0, [first; 2]),
        ("the set of register 0x400720", vec![[SECOND, 0x201, 9, 9, 9, 9]], 0, [first; 2]),
        ("the end of no frame buffer copy", vec![[SECOND, 0x603, 9, 9, 9, 9]], 0, [first; 2]),
        (
            "the flip mode of each head",
            vec![[0, 0x101, 0, 1, 0, 0], [SECOND, 0x101, words(1, 1), words(1, 4), 0, 0]],
            0, [head(1, first.cursor), head(4, first.cursor)],
        ),
        ("a cursor image", vec![image], 0, [first, head(2, set)]),
        ("a cursor image of a context with another's memory", vec![shared_image], 0, [first, head(2, shared)]),
        (
            "a cursor format of 1 after 2",
            vec![image, [SECOND, 0x10B, 1, 4, 2, 0], [SECOND, 0x10B, 1, 4, 1, 0]],
            0, [first, head(2, set)],
        ),
        (
            "a cursor that shows, moves and changes its format",
            vec![image, show, [SECOND, 0x10B, 1, 3, 640, 360], [SECOND, 0x10B, 1, 4, 2, 0]],
            0, [first, head(2, GpuCursor { position: 0x0168_0280, format: 2, shown: true, ..set })],
        ),
        (
            "a cursor that hides",
            vec![image, show, [0, 0x10C, 1, 2, 0, 0]],
            0, [first, head(2, set)],
        ),
        ("a hidden cursor with no image", vec![[0, 0x10C, 0, 2, 0, 0]], 0, [first; 2]),
        (
            "a cursor that starts again",
            vec![image, show, [SECOND, 0x10B, 1, 3, 9, 9], [SECOND, 0x10B, 1, 1, 9, 9]],
            0, [first, head(2, start)],
        ),
    ];
    for (name, calls, fifo_pauses, heads) in cases {
        let mut state = three_contexts();
        let before = state.clone();
        run_all(&mut state, &calls);
        let device = GpuDevice {
            fifo_pauses,
            heads,
            ..Default::default()
        };
        assert_eq!(state.device(), Some(&device), "{name}");
        assert_eq!(state.controls(), before.controls(), "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x215328-0x215554] is the pair of a FIFO set-up.
/// - [OFW-4.93 lv1 a:0x216414-0x2165DC] is the pair of a tile region.
/// - [OFW-4.93 lv1 a:0x216188-0x216218] is the pair of a zcull region.
/// - [OFW-4.93 lv1 a:0x215EB8-0x215F54] is the pair of one in the window.
/// - [OFW-4.93 lv1 a:0x21FFA0-0x220008] is the pair of a buffer's release.
/// - [OFW-4.93 lv1 a:0x213DCC-0x213EE0] releases the buffer that an id holds.
/// - [OFW-4.93 lv1 a:0x212D88-0x212DB0] releases the buffer that it removes.
/// - [OFW-4.93 lv1 a:0x21ACBC-0x21AD70] is the pair of the operation 0x106.
/// - [OFW-4.93 lv1 a:0x21B714-0x21B734] keeps a pause count of 0.
#[test]
fn an_operation_that_pauses_and_resumes_the_fifo_wraps_the_greatest_count_to_0() {
    const MAX: u32 = u32::MAX;
    #[rustfmt::skip]
    let cases = [
        ("a FIFO set-up", 5, [SECOND, 1, 0, 0, 0, 0], 5),
        ("a FIFO set-up", MAX, [SECOND, 1, 0, 0, 0, 0], 0),
        ("a tile region", MAX, [SECOND, 0x300, 0, 0, 0, 0], 0),
        ("a tile region that fails", MAX, [SECOND, 0x300, 4, 0, 0, 0], MAX),
        ("a zcull region", MAX, [SECOND, 0x301, 0, zcull(1, 1), 0, 0], 0),
        ("a zcull region in the window", MAX, [SECOND, 0x302, 0, zcull(1, 1), 0, 0], 0),
        ("a zcull region that fails", MAX, [SECOND, 0x301, 2, zcull(1, 1), 0, 0], MAX),
        ("a display buffer for a free id", MAX, [SECOND, 0x104, 0, words(16, 16), 0, 0], MAX),
        ("a display buffer in place of another", MAX, [SECOND, 0x104, 1, words(16, 16), 0, 0], 0),
        ("a display buffer that fails", MAX, [SECOND, 0x104, 1, words(4097, 1), 0, 0], MAX),
        ("the removal of a display buffer", MAX, [SECOND, 0x105, 1, 0, 0, 0], 0),
        ("the removal of no display buffer", MAX, [SECOND, 0x105, 0, 0, 0, 0], MAX),
        ("the clear of register 0x1588", 5, [0, 0x106, 1, 0, 0, 0], 5),
        ("the clear of register 0x1588", MAX, [0, 0x106, 1, 0, 0, 0], 0),
        ("a cursor part", MAX, [SECOND, 0x10B, 0, 1, 0, 0], MAX),
        ("a flip status", MAX, [SECOND, 0x10A, 0, 0, 1, 0], MAX),
        ("a flip mode", MAX, [0, 0x101, 0, 1, 0, 0], MAX),
    ];
    for (name, pauses, inputs, left) in cases {
        let mut state = two_contexts();
        run_all(&mut state, &[[SECOND, 0x104, 1, words(32, 32), 0, 0]]);
        state.apply(GpuChange::FifoPausesSet(pauses));
        run(&mut state, inputs);
        let device = state.device().expect("an open");
        assert_eq!(device.fifo_pauses, left, "{name} with {pauses} pauses");
    }
}

/// - [OFW-4.93 lv1 a:0x2163A8-0x2163E8] and
///   [OFW-4.93 lv1 a:0x216698-0x2166B8] move the two bounds.
/// - [OFW-4.93 lv1 a:0x216418-0x21644C] gives the index.
/// - [OFW-4.93 lv1 a:0x214CF4-0x214D2C] makes the window of 512 MB.
/// - [OFW-4.93 lv1 a:0x216628-0x216694] moves the two compression tags.
/// - [OFW-4.93 lv1 a:0x2161AC-0x21620C] stores a zcull region.
/// - [OFW-4.93 lv1 a:0x215EDC-0x215F3C] stores one in the window.
#[test]
fn a_tile_or_zcull_region_takes_the_registers_of_its_context_s_memory() {
    let format = 0x4000_2000;
    let tile = |index, [region, limit, pitch, format]: [u32; 4]| GpuDevice {
        tiles: [(
            index,
            GpuTile {
                region,
                limit,
                pitch,
                format,
            },
        )]
        .into(),
        ..Default::default()
    };
    let zcull_set = |index, [region, size, start, base, offset, first, second]: [u32; 7]| {
        let zcull = GpuZcull {
            region,
            size,
            start,
            base,
            offset,
            status: [first, second],
        };
        GpuDevice {
            zculls: [(index, zcull)].into(),
            ..Default::default()
        }
    };
    let tags = |first: u32, last: u32| 0x9C00_0000 | last << 13 | first;
    let wide = GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 1,
            system_mode: 0x400,
        },
    };
    #[rustfmt::skip]
    let cases = [
        (
            "local memory", [SECOND, 0x300, 0, words(0x0001_0011, 0x003F_0000), words(0x1400, format), 0],
            tile(3, [0x0021_0011, 0x005F_0000, 0x1400, format]),
        ),
        (
            "a compressed tile with the first tag and the last tag of the memory",
            [SECOND, 0x300, 0, 0, u64::from(tags(0, 127)), 0],
            tile(3, [MEMORY_START, MEMORY_START, 0, tags(20, 147)]),
        ),
        (
            "a compressed tile whose moved tags replace the bits of its tags",
            [SECOND, 0x300, 0, 0, u64::from(tags(12, 100)), 0],
            tile(3, [MEMORY_START, MEMORY_START, 0, tags(32, 120)]),
        ),
        (
            "a zcull region of the whole zcull memory",
            [
                SECOND, 0x301, words(3, 1), words(0x21, 0xE03F_E03F | zcull(1, 3) as u32),
                words(0, 0x10_0000), words(0x31, 0x32),
            ],
            zcull_set(6, [0x21, 0xE03F_E03F | zcull(1, 3) as u32, 0x2000, MEMORY_START, 0x10_0000, 0x31, 0x32]),
        ),
        (
            "a zcull region of the end of the zcull memory in the window",
            [SECOND, 0x302, words(0xFFFF_FFFF, 0), zcull(2, 1), words(0x1000, 0x20_0000), 9],
            zcull_set(5, [0, zcull(2, 1) as u32, 0x3000, 0x9000_0006, 0x20_0000, 0, 9]),
        ),
        (
            "a zcull region in a window of 512 MB",
            [gpu_context_handle(2), 0x302, 0, 0, words(1, 0), 0],
            zcull_set(5, [0, 0, 0x2001, 0xC000_0000, 0, 0, 0]),
        ),
        (
            "a zcull region of no size past the start of the zcull memory",
            [SECOND, 0x301, 0, 0, words(1, 0), 0],
            zcull_set(5, [0, 0, 0x2001, MEMORY_START, 0, 0, 0]),
        ),
        (
            "main memory",
            [SECOND, 0x300, words(1, 3), words(0x8FFF_0002, 0x8FFF_0000), words(0x800, 0), 0],
            tile(6, [0x9FFF_0002, 0x9FFF_0000, 0x800, 0]),
        ),
        (
            "a local region with a main memory limit that wraps at 32 bits",
            [SECOND, 0x300, 0, words(0x0001_0000, 0xFFFF_0000), 0, 0],
            tile(3, [0x0021_0000, 0x0FFF_0000, 0, 0]),
        ),
        (
            "the last step of a window of 512 MB",
            [gpu_context_handle(2), 0x300, 0, words(0x9FFF_0002, 0x9FFF_0000), 0, 0],
            tile(3, [0xDFFF_0002, 0xDFFF_0000, 0, 0]),
        ),
        (
            "the 4.93 kernel's call for a context that it frees",
            [SECOND, 0x300, 1, 0, 0, 0],
            tile(4, [MEMORY_START, MEMORY_START, 0, 0]),
        ),
    ];
    for (name, inputs, device) in cases {
        let mut state = two_contexts();
        state.apply(wide.clone());
        run_all(&mut state, &[inputs]);
        assert_eq!(state.device(), Some(&device), "{name}");
    }
}

/// - [OFW-4.93 lv1 a:0x210DD4-0x210DF4] checks the context first.
/// - [OFW-4.93 lv1 a:0x210E10-0x211170] compares r4 with each operation.
/// - [OFW-4.93 lv1 a:0x213D14-0x213D54] refuses a display buffer.
/// - [OFW-4.93 lv1 a:0x211120-0x211140] drops the r3 of that refusal.
/// - [OFW-4.93 lv1 a:0x224FD8-0x224FE8] refuses a flip of a head above 1.
/// - [OFW-4.93 lv1 a:0x2238F8] refuses a display frequency of a head above 1.
/// - [OFW-4.93 lv1 a:0x223908-0x223948] refuses a display frequency event.
/// - [OFW-4.93 lv1 a:0x223950-0x223964] refuses a display frequency.
/// - [OFW-4.93 lv1 a:0x223A14-0x223A18] is a second refusal of a display frequency.
/// - [OFW-4.93 lv1 a:0x2133A0-0x2133F0] refuses a label above 15.
/// - [OFW-4.93 lv1 a:0x222590-0x2225FC] refuses a copy with no set-up.
/// - [OFW-4.93 lv1 a:0x22244C-0x2224D0] refuses a wait with no set-up.
/// - [OFW-4.93 lv1 a:0x216658-0x216670] refuses a compression tag.
/// - [OFW-4.93 lv1 a:0x21605C-0x216074] and
///   [OFW-4.93 lv1 a:0x2160E8-0x216120] refuse a zcull region.
/// - [OFW-4.93 lv1 a:0x215DE8-0x215E00] and
///   [OFW-4.93 lv1 a:0x215E30-0x215E5C] refuse one in the window.
#[test]
fn a_refused_call_gets_its_r3_and_changes_nothing() {
    let free = gpu_context_handle(2);
    let size = MEMORY_SIZE as u32;
    let illegal = GPU_CONTEXT_ATTRIBUTE_R3;
    let unknown = GPU_CONTEXT_ATTRIBUTE_UNKNOWN_R3;
    let not_set_up = 0xFFFF_FFF5;
    let tags = |first: u64, last: u64| 7 << 26 | last << 13 | first;
    #[rustfmt::skip]
    let cases = [
        ("a FIFO set-up of a free slot", [free, 1, 0, 0, 0, 0], illegal),
        ("a compressed tile past the end of the memory", [SECOND, 0x300, 0, words(size, 0), 7 << 26, 0], illegal),
        ("a compressed tile with a first tag past the tags of the memory", [SECOND, 0x300, 0, 0, tags(128, 0), 0], illegal),
        ("a compressed tile with a last tag past the tags of the memory", [SECOND, 0x300, 0, 0, tags(0, 128), 0], illegal),
        ("a cursor head with a high word", [SECOND, 0x10B, 1 << 32, 1, 0, 0], illegal),
        ("a cursor hide with a high word in its head", [0, 0x10C, 1 << 32, 2, 0, 0], illegal),
        ("a cursor hide with a high word in r6", [0, 0x10C, 0, words(1, 2), 0, 0], illegal),
        ("a cursor image at the end of the memory", [SECOND, 0x10B, 0, 2, MEMORY_SIZE, 0], illegal),
        ("a cursor image at the greatest offset", [SECOND, 0x10B, 0, 2, 0xFFFF_F800, 0], illegal),
        ("a cursor image off its alignment", [SECOND, 0x10B, 0, 2, 0x400, 0], illegal),
        ("a cursor image that ends past the memory", [SECOND, 0x10B, 0, 2, MEMORY_SIZE - 0x3800, 0], illegal),
        ("a cursor neither shown nor hidden", [0, 0x10C, 0, 3, 0, 0], illegal),
        ("a cursor part with a high word", [SECOND, 0x10B, 0, words(1, 1), 0, 0], illegal),
        ("a display buffer 4097 pixels wide", [SECOND, 0x104, 0, words(4097, 1), 0, 0], 0),
        ("a display buffer 4097 rows high", [SECOND, 0x104, 0, words(1, 4097), 0, 0], 0),
        ("a display buffer at the greatest offset", [SECOND, 0x104, 0, words(16, 16), words(0, u32::MAX), 0], 0),
        ("a display buffer up to the end of the memory", [SECOND, 0x104, 0, words(1024, 1024), 0, 0], 0),
        ("a display buffer with the id 8", [SECOND, 0x104, 8, words(16, 16), 0, 0], 0),
        ("a display buffer, empty, at the end of the memory", [SECOND, 0x104, 0, 0, words(0, size), 0], 0),
        ("a display frequency 0", [0, 0x108, 1, 0, 1, 0], illegal),
        ("a display frequency 0 with a high word of 1", [0, 0x108, 1, 1 << 32, 1, 0], illegal),
        ("a display frequency 5", [0, 0x108, 1, 5, 1, 0], illegal),
        ("a display frequency event 0", [0, 0x108, 1, 2, 0, 0], illegal),
        ("a display frequency event 3", [0, 0x108, 1, 2, 3, 0], illegal),
        ("a display frequency event 3 of head 0", [0, 0x108, 0, 3, 3, 0], illegal),
        ("a display frequency of head 2", [0, 0x108, 2, 2, 1, 0], illegal),
        ("a flip of a free slot", [free, 0x102, 0, 0, 0, 0], illegal),
        ("a flip status index with a high word", [SECOND, 0x10A, 1 << 32, 0, 1, 0], illegal),
        ("a frame buffer copy of a free slot", [free, 0x601, 0, 0, 0, 0], illegal),
        ("a frame buffer copy wait with no set-up", [SECOND, 0x602, 0, 0, 0, 0], not_set_up),
        ("a frame buffer copy with no set-up", [SECOND, 0x601, 0, 0, 0, 0], not_set_up),
        ("a label 16", [SECOND, 0x400, 16, 1, 0, 0], illegal),
        ("a show with no cursor image", [0, 0x10C, 0, 1, 0, 0], illegal),
        ("a tile of a memory with no tile", [gpu_context_handle(0), 0x300, 0, 0, 0, 0], illegal),
        ("a tile past the tiles of the memory", [SECOND, 0x300, 4, 0, 0, 0], illegal),
        ("a tile that starts at the end of the memory", [SECOND, 0x300, 0, words(size, 0), 0, 0], illegal),
        ("a tile that starts at the end of the window", [SECOND, 0x300, 0, words(0x9000_0000, 0), 0, 0], illegal),
        ("a zcull region 64 steps high", [SECOND, 0x301, 0, zcull(1, 64), words(1, 0), 0], illegal),
        ("a zcull region 64 steps wide", [SECOND, 0x301, 0, zcull(64, 1), words(1, 0), 0], illegal),
        ("a zcull region in the window past the zcull units", [SECOND, 0x302, 2, zcull(1, 1), 0, 0], illegal),
        ("a zcull region in the window that ends past the zcull memory", [SECOND, 0x302, 0, zcull(1, 4), 0, 0], illegal),
        ("a zcull region of a memory with no zcull unit", [gpu_context_handle(0), 0x301, 0, zcull(1, 1), 0, 0], illegal),
        ("a zcull region of no size at the start of the zcull memory", [SECOND, 0x301, 0, 0, 0, 0], illegal),
        ("a zcull region past the zcull units", [SECOND, 0x301, 2, zcull(1, 1), 0, 0], illegal),
        ("a zcull region that ends 1 byte past the zcull memory", [SECOND, 0x301, 0, zcull(1, 1), words(0x2001, 0), 0], illegal),
        ("a zcull region that starts at the end of the zcull memory", [SECOND, 0x301, 0, 0, words(0x3000, 0), 0], illegal),
        ("an unknown operation of a free slot", [free, 0x42, 0, 0, 0, 0], illegal),
        ("cursor format 0", [SECOND, 0x10B, 0, 4, 0, 0], illegal),
        ("cursor format 3", [SECOND, 0x10B, 0, 4, 3, 0], illegal),
        ("cursor part 0", [SECOND, 0x10B, 0, 0, 0, 0], illegal),
        ("cursor part 5", [SECOND, 0x10B, 0, 5, 0, 0], illegal),
        ("flip mode 0", [0, 0x101, 0, 0, 0, 0], illegal),
        ("flip mode 5", [0, 0x101, 0, 5, 0, 0], illegal),
        ("flip status word 8", [SECOND, 0x10A, 8, 0, 1, 0], illegal),
        ("operation 0 of a context", [SECOND, 0, 0, 0, 0, 0], unknown),
        ("operation 0x107 with no context", [0, 0x107, 0, 0, 0, 0], unknown),
        ("operation 0x42 of a context", [SECOND, 0x42, 0, 0, 0, 0], unknown),
        ("operation 0x501 with no context", [0, 0x501, 0, 0, 0, 0], unknown),
        ("the cursor of head 2", [SECOND, 0x10B, 2, 1, 0, 0], illegal),
        ("the cursor of head 2 hidden", [0, 0x10C, 2, 2, 0, 0], illegal),
        ("the flip mode of head 2", [0, 0x101, 2, 1, 0, 0], illegal),
        ("the flip of head 2", [SECOND, 0x102, 2, 0, 0, 0], illegal),
    ];
    for (name, inputs, r3) in cases {
        let mut state = two_contexts();
        let before = state.clone();
        assert_eq!(run(&mut state, inputs), r3, "{name}");
        assert_eq!(state, before, "{name}");
    }
    let mut closed = GpuState::default();
    let resume = [0, 3, 0, 0, 0, 0];
    assert_eq!(run(&mut closed, resume), GPU_CONTEXT_ATTRIBUTE_R3);
    assert_eq!(closed, GpuState::default());
    // A region of no size at the start of the GPU's zcull memory has a last
    // unit that wraps to 0xFFFFFFFF [OFW-4.93 lv1 a:0x216104-0x216120].
    // Compression tag 1 starts at the end of the 256 bytes of compression
    // tags. lv1 compares 32 bits, so the high word of that amount does not
    // count [OFW-4.93 lv1 a:0x216634-0x216660].
    let mut at_0 = two_contexts();
    let one = |amount| GpuMemoryShare {
        amount,
        first: 0,
        units: 1,
    };
    at_0.apply(GpuChange::MemoryAllocated {
        slot: 0,
        allocation: GpuMemoryAllocation {
            lpar_address: 0x7000_2000_0000,
            shares: [
                one(0x10_0000),
                one(1 << 42 | 0x100),
                one(0x1000),
                one(1),
                one(1),
            ],
        },
    });
    let before = at_0.clone();
    for (operation, r7) in [(0x301, 0), (0x302, 0), (0x300, tags(1, 0))] {
        let inputs = [gpu_context_handle(0), operation, 0, 0, r7, 0];
        assert_eq!(run(&mut at_0, inputs), illegal, "{operation:#x}");
        assert_eq!(at_0, before, "{operation:#x}");
    }
}

#[test]
fn the_dispatch_answers_a_resume_after_the_open() {
    assert!(crate::answered_numbers().contains(&GPU_CONTEXT_ATTRIBUTE));
    let mut hv = crate::Hypervisor::new();
    hv.set_firmware("4.93");
    let open = HypercallRequest {
        number: GPU_OPEN,
        ..request([0; 6])
    };
    hv.dispatch(&open);
    let resume = hv.dispatch(&request([0, 3, 0, 0, 0, 0]));
    let HypercallDisposition::Answered(answer) = resume else {
        panic!("not answered: {resume:?}");
    };
    assert_eq!(answer.r3, 0);
}

#[test]
fn a_call_that_the_model_does_not_answer_is_refused_by_name() {
    let refused = |state: &GpuState, inputs, firmware, what| {
        assert_eq!(
            attribute(&request(inputs), firmware, state),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: GPU_CONTEXT_ATTRIBUTE,
                unit: UnitId::new(1),
                pc: KERNEL_SC,
                what,
            }),
            "{inputs:x?} {firmware:?}"
        );
    };
    let state = two_contexts();
    let named: Vec<u32> = (0..0x1000)
        .filter(|&operation| unmodelled(operation).is_some())
        .collect();
    assert_eq!(named, GPU_ATTRIBUTE_OTHER_OPERATIONS);
    for operation in GPU_ATTRIBUTE_OTHER_OPERATIONS {
        let missing = unmodelled(operation).expect("a refusal for each operation");
        assert!(missing.what.thing.contains(&format!(" {operation:#x},")));
        let inputs = [SECOND, u64::from(operation), 0, 0, 0, 0];
        refused(&state, inputs, Some("4.93"), missing.what);
    }
    let unaligned = [SECOND, 0x104, 0, words(16, 16), words(0, 8), 0];
    refused(&state, unaligned, Some("4.93"), UNALIGNED_BUFFER.what);
    let resume = [0, 3, 0, 0, 0, 0];
    for firmware in [None, Some("4.92")] {
        refused(&state, resume, firmware, UNREAD_FIRMWARE.what);
    }
    let mut no_memory = state;
    no_memory.apply(GpuChange::ContextAllocated {
        slot: 2,
        context: GpuContext {
            memory_slot: 9,
            system_mode: 0,
        },
    });
    let tile = [gpu_context_handle(2), 0x300, 0, 0, 0, 0];
    refused(&no_memory, tile, Some("4.93"), NO_MEMORY.what);
}
