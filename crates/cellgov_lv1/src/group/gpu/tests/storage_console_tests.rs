//! Holds the labels of a new context to the ones of a game's context in
//! [`GPU_DRIVER_INFO_CAPTURE`].

use super::tests::Machine;
use super::*;
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ALLOCATE;
use cellgov_ps3_abi::lv1::gpu::GPU_DRIVER_INFO_CAPTURE;

/// Where the payload of the capture holds the labels.
const CAPTURED_AT: usize = 0x100;

/// The words that the capture and the labels of a new context hold
/// differently, with the captured word.
const LATER_WRITES: [(usize, u32); 3] = [(0, 0), (0x10, 0), (0x20, 1)];

#[test]
fn a_game_s_labels_hold_the_console_s_words_but_for_the_later_writes() {
    let path = cellgov_micro_suite::required_capture!(GPU_DRIVER_INFO_CAPTURE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = &payload[CAPTURED_AT..][..GPU_LABELS_BYTES as usize];
    let console = console.as_chunks::<4>().0.iter();

    // The console's game has the context in slot 1, with the mode 0x200.
    let mut machine = Machine::with_memory();
    for mode in [0x820, 0x200] {
        let context = [0x5A5A_5A5A, mode];
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    }
    let labels = machine.words(reports_real(1), GPU_LABELS_BYTES / 4);
    let different: Vec<_> = (0..)
        .step_by(4)
        .zip(console.map(|&word| u32::from_be_bytes(word)).zip(labels))
        .filter(|(_, (console, lv1))| console != lv1)
        .map(|(at, (console, _))| (at, console))
        .collect();
    assert_eq!(different, LATER_WRITES);
}
