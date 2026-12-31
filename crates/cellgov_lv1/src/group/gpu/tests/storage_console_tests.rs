//! Holds the labels of a new context to the ones of a game's context in
//! [`GPU_DRIVER_INFO_CAPTURE`], and a word of the local memory to the loads
//! of a game in the capture `lv2_address_space`.

use super::tests::Machine;
use super::*;
use cellgov_ps3_abi::lv1::call::GPU_CONTEXT_ALLOCATE;
use cellgov_ps3_abi::lv1::gpu::GPU_DRIVER_INFO_CAPTURE;

/// Where the payload of the capture holds the labels.
const CAPTURED_AT: usize = 0x100;

/// The byte offset and the captured value of each word that differs from the
/// labels of a new context.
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

#[test]
fn a_word_of_the_local_memory_reads_as_on_the_console_before_and_after_a_store() {
    let path = cellgov_micro_suite::required_capture!("lv2_address_space", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console: Vec<u32> = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&word| u32::from_be_bytes(word))
        .collect();
    assert_eq!([console[0], console[41]], [0, 0], "the game ran to its end");

    // The game loads the word 0x10000 bytes into its local memory, stores
    // this value there and loads the word again.
    const STORED: u32 = 0xC0DE_1569;
    let at = GPU_LOCAL_MEMORY_REAL + 0x1_0000;
    let mut machine = Machine::with_memory();
    assert_eq!(machine.words(at, 1), [console[48]]);
    let word = ByteRange::new(GuestAddr::new(at), 4).expect("range");
    let stored = STORED.to_be_bytes();
    machine.mem.apply_commit(word, &stored).expect("the store");
    assert_eq!(machine.words(at, 1), [console[49]]);
}
