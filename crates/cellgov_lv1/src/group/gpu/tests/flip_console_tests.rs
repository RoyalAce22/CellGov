//! Holds the flip of a display buffer to the captures of games that flip
//! through libgcm.
//!
//! Facts: `lv1.gpu.flips.method_flip`, `lv1.gpu.flips.console_words`,
//! `lv1.gpu.flips.console_status`.

use std::path::Path;

use super::super::display_event::tests::{block, machine, raise};
use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use cellgov_micro_suite::required_capture;
use cellgov_ps3_abi::hw::rsx::{GCM_DRIVER_QUEUE, GCM_FLIP_HEAD};
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ATTRIBUTE;
use cellgov_ps3_abi::lv2::rsx::driver_info::{
    FLIP_DONE, FLIP_HEAD, HEAD_FLIP_FLAGS_OFFSET, HEAD_STRIDE,
};

/// The console's game has the context in slot 1.
const GAME: u64 = FIRST_CONTEXT ^ 1;

const HEAD: u64 = FLIP_HEAD as u64;

/// The payload words of the capture frame at `path`.
fn console_words(path: &Path) -> Vec<u32> {
    let payload = cellgov_micro_suite::frame_payload(path);
    let words = payload.as_chunks::<4>().0.iter();
    words.map(|&word| u32::from_be_bytes(word)).collect()
}

/// The status that libgcm gives for the flip head: 0 when the done bit is
/// set, and 1 when it is clear.
fn libgcm_flip_status(machine: &Machine) -> u32 {
    let at = HEAD_FLIP_FLAGS_OFFSET + FLIP_HEAD * HEAD_STRIDE;
    u32::from(machine.words(block(1) + at as u64, 1)[0] & FLIP_DONE == 0)
}

#[test]
fn libgcm_s_flip_of_a_display_buffer_completes_as_on_the_console() {
    // Words 21 and 22 on: the count and the words of the commands that
    // gcmSetFlip wrote for display buffer 0.
    let commands = required_capture!("rsx_channel_rw_select_flip", "cgov_frame.bin");
    let commands = console_words(&commands);
    let commands = &commands[22..][..commands[21] as usize];
    let argument = |method: u16| {
        let header = 1 << 18 | (u32::from(method) + 4 * FLIP_HEAD as u32);
        let at = commands.iter().position(|&word| word == header);
        u64::from(commands[at.expect("a method of the flip head") + 1])
    };
    let queued = argument(GCM_DRIVER_QUEUE);
    let named = argument(GCM_FLIP_HEAD);
    // The status bits, the flip status after the reset, a poll count and the
    // last flip status of a flip of display buffer 0.
    let flip = required_capture!("rsx_flip_status_transition", "cgov_frame.bin");
    let flip = console_words(&flip);
    assert_eq!(flip[0], 0, "each step of the program succeeded");

    // For VSYNC, libgcm sends lv1's flip mode 2 or 3. The captures do not show
    // which of the two it sent. Mode 3 completes at the end of the timer that
    // the display event sets.
    for (mode, events) in [(2, 1), (3, 2)] {
        let mut machine = machine(&[0x820, 0x200]);
        // The memory of this machine does not hold the 1920x1080 buffer of
        // the console.
        let calls = [
            [GAME, 0x104, 0, 16 << 32 | 16, 64 << 32],
            [GAME, 0x101, HEAD, mode, 0],
            [GAME, 0x10A, HEAD, 0x7FFF_FFFF, 0],
            [GAME, 0x103, HEAD, queued, 0],
        ];
        for call in calls {
            assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &call), 0, "{call:x?}");
        }
        assert_eq!(libgcm_flip_status(&machine), flip[1], "mode {mode}");
        // The method of the flip drops the r3 of the operation.
        machine.call(GPU_CONTEXT_ATTRIBUTE, &[GAME, 0x102, HEAD, named]);
        for _ in 0..events {
            assert_eq!(libgcm_flip_status(&machine), flip[1], "mode {mode}");
            raise(&mut machine, 0).expect("the event");
        }
        assert_eq!(libgcm_flip_status(&machine), flip[3], "mode {mode}");
    }
}
