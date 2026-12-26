//! Holds the pending bits after a display event to the flag words that a
//! game read in the `rsx_driver_queue_flags` capture.
//!
//! Facts: `lv1.gpu.display_event.console_rate`.

use super::tests::{block, machine, raise, store};
use cellgov_ps3_abi::lv2::rsx::driver_info::{
    DRIVER_QUEUE_PENDING, DRIVER_QUEUE_SLOTS, FLIP_HEAD, HEAD_FLIP_FLAGS_OFFSET, HEAD_STRIDE,
};

// Frame word indices, from the probe's `ppu/frame_layout.h`.
const W_FIRST_FAIL: usize = 17;
const W_METHODS_SENT: usize = 22;
const W_METHODS: usize = 52;
const METHOD_WORDS: usize = 5;
const METHODS: usize = DRIVER_QUEUE_SLOTS * 69;

#[test]
fn an_event_leaves_the_flag_words_that_the_console_s_sleep_leaves() {
    // The console's display event comes about once in 8 records, so most
    // records of the flip head show none. The 69 records of each other slot
    // sleep 138 ms in all, so some of them had an event in the sleep, and
    // none lost its bit.
    let path = cellgov_micro_suite::required_capture!("rsx_driver_queue_flags", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words = payload.as_chunks::<4>().0.iter();
    let words: Vec<u32> = words.map(|&word| u32::from_be_bytes(word)).collect();
    assert_eq!(words[W_FIRST_FAIL], 0, "no step failed");
    assert_eq!(words[W_METHODS_SENT], METHODS as u32);
    // The console's game has the context in slot 1.
    let mut machine = machine(&[0x820, 0x200]);
    let mut lost = 0;
    let records = words[W_METHODS..][..METHODS * METHOD_WORDS]
        .as_chunks::<METHOD_WORDS>()
        .0
        .iter();
    for (index, record) in records.enumerate() {
        let (head, at_reference, after_sleep) = (record[0] as usize, record[3], record[4]);
        assert_ne!(at_reference & DRIVER_QUEUE_PENDING, 0, "record {index}");
        if head == FLIP_HEAD {
            if at_reference == after_sleep {
                continue;
            }
            lost += 1;
        }
        let at = block(1) + (HEAD_FLIP_FLAGS_OFFSET + head * HEAD_STRIDE) as u64;
        store(&mut machine, at, &at_reference.to_be_bytes());
        raise(&mut machine, 0).expect("the event");
        assert_eq!(machine.words(at, 1), [after_sleep], "record {index}");
    }
    assert_ne!(lost, 0, "a record of the flip head lost its bit");
}
