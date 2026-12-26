//! Holds the FIFO set-up, flip status, flip mode, display buffer and cursor
//! operations to the captures of games that send them through libgcm.
//!
//! [`cellgov_ps3_abi::lv2::rsx::package::FLIP_STATUS`] gives the masks and
//! the values that libgcm sends.

use super::tests::{run, two_contexts, words, SECOND};
use super::*;
use crate::group::gpu::GpuMemoryAllocation;
use cellgov_ps3_abi::lv2::rsx::driver_info::{
    FLIP_DONE, FLIP_HEAD, HEAD_FLIP_FLAGS_OFFSET, HEAD_STRIDE, MEMORY_SIZE_OFFSET,
};

/// Where the payload of `lv2_rsx_answers` holds the driver info block.
const ANSWERS_DRIVER_INFO: usize = 0x1100;

/// The payload words of a capture, in which word 0 is 0 when each step of
/// the program succeeded.
macro_rules! console_words {
    ($id:literal) => {{
        let path = cellgov_micro_suite::required_capture!($id, "cgov_frame.bin");
        let console: Vec<u32> = cellgov_micro_suite::frame_payload(&path)
            .chunks_exact(4)
            .map(|word| u32::from_be_bytes(word.try_into().expect("4 bytes")))
            .collect();
        assert_eq!(console[0], 0, "the program succeeded on the console");
        console
    }};
}

/// The status that libgcm derives from a flip status word: 0 when the
/// done bit is set, and 1 when it is clear.
fn libgcm_flip_status(word: u32) -> u32 {
    u32::from(word & FLIP_DONE == 0)
}

#[test]
fn libgcm_s_reset_and_set_calls_read_back_as_the_console_s() {
    let console = console_words!("rsx_flip_status_set");
    assert_eq!(console.len(), 5);
    let mut state = two_contexts();
    let calls = [(0x7FFF_FFFF, 0), (0, 0x8000_0000)];
    for (index, status) in console[1..].iter().enumerate() {
        let (mask, value) = calls[index % 2];
        let inputs = [SECOND, 0x10A, FLIP_HEAD as u64, mask, value, 0];
        assert_eq!(run(&mut state, inputs), 0, "call {index}");
        let word = state.controls()[&1].flip_status[FLIP_HEAD];
        assert_eq!(libgcm_flip_status(word), *status, "call {index}");
    }
}

/// The calls that libgcm's init sends. The init fails when the FIFO set-up
/// fails, so a console program whose init succeeded got an r3 of 0.
///
/// Facts: `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.1`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.2`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.3`.
const LIBGCM_INIT_CALLS: [[u64; 6]; 3] = [
    [SECOND, 1, 0x1000, 0x1000, 0, 0],
    [SECOND, 0x10A, 0, 0, 0x8000_0000, 0],
    [SECOND, 0x10A, 1, 0, 0x8000_0000, 0],
];

#[test]
fn libgcm_s_init_leaves_the_flip_status_words_of_the_console() {
    let console = console_words!("lv2_rsx_answers");
    let mut state = two_contexts();
    for inputs in LIBGCM_INIT_CALLS {
        assert_eq!(run(&mut state, inputs), 0, "{inputs:x?}");
    }
    let expected: [u32; GPU_FLIP_STATUS_WORDS] = std::array::from_fn(|index| {
        console[(ANSWERS_DRIVER_INFO + HEAD_FLIP_FLAGS_OFFSET + index * HEAD_STRIDE) / 4]
    });
    assert_eq!(state.controls()[&1].flip_status, expected);
}

/// Two contexts, of which the second has the memory of a game's context on
/// the console.
fn console_memory() -> GpuState {
    let answers = console_words!("lv2_rsx_answers");
    let megabytes = answers[(ANSWERS_DRIVER_INFO + MEMORY_SIZE_OFFSET) / 4] >> 20;
    let mut state = two_contexts();
    let mut shares = [GpuMemoryShare::default(); 5];
    shares[0] = GpuMemoryShare {
        amount: u64::from(megabytes) << 20,
        first: 0,
        units: megabytes,
    };
    state.apply(GpuChange::MemoryAllocated {
        slot: 1,
        allocation: GpuMemoryAllocation {
            lpar_address: 0x7000_2000_0000,
            shares,
        },
    });
    state
}

/// The payload of a capture as the count of the steps that ended and the
/// result of each step.
macro_rules! console_steps {
    ($id:literal) => {{
        let words = console_words!($id);
        let steps: Vec<u64> = words
            .chunks_exact(2)
            .map(|pair| super::tests::words(pair[0], pair[1]))
            .collect();
        assert_eq!(steps[0], steps.len() as u64 - 1, "each step ended");
        steps[1..].to_vec()
    }};
}

/// Whether lv1 takes each of `calls`, which one libgcm call sends. The
/// result of the libgcm call is then 0. It is an error when lv1 refuses one.
///
/// Facts: `lv1.gpu.4_93_kernel_s_calls_of_gpu_context_attribute.8`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.4`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.5`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.6`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.7`,
/// `lv1.gpu.libgcm_s_calls_of_gpu_context_attribute.8`.
fn takes(state: &mut GpuState, calls: &[[u64; 6]]) -> bool {
    calls.iter().all(|&inputs| run(state, inputs) == 0)
}

#[test]
fn the_flip_modes_that_the_console_takes_from_libgcm_are_taken() {
    let vsync = console_steps!("rsx_flip_mode_vsync");
    let hsync = console_steps!("rsx_flip_mode_hsync");
    // For VSYNC, libgcm sends lv1's flip mode 2 or 3. The captures do not show
    // which of the two it sent, and these cases send 2.
    let cases = [
        ("VSYNC", 2, vsync[2]),
        ("VSYNC before HSYNC", 2, hsync[1]),
        ("HSYNC", 1, hsync[2]),
        ("VSYNC after HSYNC", 2, hsync[3]),
    ];
    let mut state = two_contexts();
    for (name, mode, console) in cases {
        let inputs = [SECOND, 0x101, FLIP_HEAD as u64, mode, 0, 0];
        assert_eq!(takes(&mut state, &[inputs]), console == 0, "{name}");
        let device = state.device().expect("a GPU open");
        assert_eq!(u64::from(device.heads[FLIP_HEAD].flip_mode), mode, "{name}");
    }
}

#[test]
fn the_cursor_calls_that_the_console_takes_from_libgcm_are_taken() {
    const HEAD: u64 = 1;
    let console = console_steps!("rsx_cursor_update");
    assert_eq!(console.len(), 10);
    let image = console[2];
    let set = |part, value, y| [SECOND, 0x10B, HEAD, part, value, y];
    let place = set(3, 100, 100);
    let hide = [SECOND, 0x10C, HEAD, 2, 0, 0];
    let show = [SECOND, 0x10C, HEAD, 1, 0, 0];
    let cases = [
        ("init", vec![set(1, 0, 0)], console[1], None, false),
        (
            "set the image and the position",
            vec![set(2, image, 0), place],
            console[5],
            Some(1),
            false,
        ),
        // The kernel can also give 0 for a show of the cursor that it does not
        // send, so the capture of a show alone does not prove that lv1 took it.
        ("enable", vec![hide, place, show], console[7], Some(1), true),
        ("disable", vec![hide, place], console[9], Some(1), false),
    ];
    let mut state = console_memory();
    for (name, calls, console, owner, shown) in cases {
        assert_eq!(takes(&mut state, &calls), console == 0, "{name}");
        let cursor = state.device().expect("a GPU open").heads[1].cursor;
        assert_eq!((cursor.owner, cursor.shown), (owner, shown), "{name}");
    }
}

#[test]
fn the_display_buffer_that_the_console_flips_to_is_registered() {
    let flip = console_words!("rsx_flip_status_transition");
    let done = libgcm_flip_status(FLIP_DONE);
    assert_eq!(flip[3], done, "the flip completed on the console");
    let mut state = console_memory();
    let inputs = [SECOND, 0x104, 0, words(1920, 1080), words(1920 * 4, 0), 0];
    assert_eq!(run(&mut state, inputs), 0);
    let buffer = GpuDisplayBuffer {
        width: 1920,
        height: 1080,
        pitch: 1920 * 4,
        // The capture does not hold the offset of the display buffer that its
        // program registered, so this test sends 0.
        offset: 0,
    };
    assert_eq!(state.controls()[&1].display_buffers[0], Some(buffer));
}
