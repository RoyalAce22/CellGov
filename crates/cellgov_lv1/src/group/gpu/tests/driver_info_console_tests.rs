//! Holds the driver info block to the one of a game's context in
//! [`GPU_DRIVER_INFO_CAPTURE`] and in [`GPU_CHIP_VALUES_CAPTURE`].

use super::super::GpuMemoryShare;
use super::*;

/// Where the payload of the capture holds the block.
const CAPTURED_AT: usize = 0x1100;

/// The words that the capture and a new block hold differently, with the
/// captured word. The 4.93 kernel, libgcm and the GPU's interrupts wrote
/// them after lv1 made the context.
const LATER_WRITES: [(usize, u32); 8] = [
    (0x10C0, 0x8000_0000),
    (0x1100, 0x8000_0000),
    (0x1114, 0xD058_8518),
    (0x112C, 4),
    (0x1134, 0x44),
    (GPU_DRIVER_INFO_CAUSES, 2),
    (GPU_DRIVER_INFO_CAUSE_MASK, 4),
    (offset::HANDLER_QUEUE_OFFSET, 0x8D00_2700),
];

fn words(bytes: &[u8]) -> Vec<u32> {
    let (words, rest) = bytes.as_chunks::<4>();
    assert!(rest.is_empty());
    words.iter().map(|&word| u32::from_be_bytes(word)).collect()
}

/// The kernel asks for these amounts for a game
/// [PS3DEVWIKI-HV-SYSCALL-REF s:lv1_gpu_memory_allocate].
fn game_context() -> DriverInfo {
    let share = |amount, units| GpuMemoryShare {
        amount,
        first: 0,
        units,
    };
    DriverInfo {
        slot: 1,
        // No word of the block holds the memory slot, which differs from the
        // context slot here.
        context: GpuContext {
            memory_slot: 0,
            system_mode: 0x200,
        },
        allocation: GpuMemoryAllocation {
            lpar_address: 0,
            shares: [
                share(0x0EA0_0000, 0xEA),
                share(0x8_0000, 0x200),
                share(0x30_0000, 0x300),
                share(15, 15),
                share(8, 8),
            ],
        },
        outlet: 0x39,
    }
}

#[test]
fn a_game_s_block_holds_the_console_s_words_but_for_the_later_writes() {
    let path = cellgov_micro_suite::required_capture!(GPU_DRIVER_INFO_CAPTURE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = words(&payload[CAPTURED_AT..]);
    assert_eq!(console.len(), 0x12F8 / 4);
    let block = words(&game_context().bytes());
    let different: Vec<_> = (0..)
        .step_by(4)
        .zip(console.iter().zip(&block))
        .filter(|(_, (console, lv1))| console != lv1)
        .map(|(at, (&console, _))| (at, console))
        .collect();
    assert_eq!(different, LATER_WRITES);
}

#[test]
fn a_game_s_block_holds_the_console_s_clocks_and_unit_masks() {
    let path = cellgov_micro_suite::required_capture!(GPU_CHIP_VALUES_CAPTURE, "cgov_frame.bin");
    let console = words(&cellgov_micro_suite::frame_payload(&path));
    assert_eq!(console[..2], [0, 0], "the program ran to its end");
    let block = words(&game_context().bytes());
    let held = [0, 0x0C, 0x10, 0x14, 0x28, GPU_DRIVER_INFO_UNIT_MASKS].map(|at| block[at / 4]);
    assert_eq!(held, console[2..]);
}

/// - [OFW-4.93 lv1 a:0x2147B0-0x2147D8] fills the whole block.
/// - [OFW-4.93 lv1 a:0x214B80-0x214BD0] stores the words from +0x2B5C.
/// - [OFW-4.93 lv1 a:0x214CD4-0x214CF0] takes the wide window.
/// - [OFW-4.93 lv1 a:0x214DAC-0x214DD8] starts it at the slot's segment.
/// - [OFW-4.93 lv1 a:0x214F24-0x214F3C] clears bit 0x40 of the mode.
/// - [OFW-4.93 lv1 a:0x213200-0x213228] makes the video DMA object.
/// - [OFW-4.93 lv1 a:0x213660-0x213668] stores a cause mask of 0.
#[test]
fn the_mode_and_the_memory_give_the_words_that_no_capture_shows() {
    let mut info = game_context();
    info.allocation.shares[0].first = 0x12;
    let word = |info: &DriverInfo, at: usize| words(&info.bytes())[at / 4];
    let tail = [0x2B58, 0x2B5C, 0x2B60, 0x2B68].map(|at| word(&info, at));
    assert_eq!(tail, [0, 0x0120_0000, 0x9000_0000, 0]);
    // Each row: the mode, the word at +0x54, the video DMA handle at +0x78
    // and the cause mask.
    let rows = [
        (0x820, 0x820, 0xBAD6_8000, 0),
        (0x48, 0x08, 0, u32::MAX),
        (0x40, 0x40, 0, u32::MAX),
        (0xF_0000_0020, 0x20, 0xBAD6_8000, u32::MAX),
    ];
    for (mode, kept, video, mask) in rows {
        info.context.system_mode = mode;
        let found = [0x54, 0x78, 0x12C0].map(|at| word(&info, at));
        assert_eq!(found, [kept, video, mask], "{mode:#x}");
    }
    info.context.system_mode = 0x400;
    assert_eq!(
        word(&info, 0x2B60),
        0xA000_0000,
        "the wide window of slot 1"
    );
    assert_eq!(info.bytes().len(), 0x2BA0);
}
