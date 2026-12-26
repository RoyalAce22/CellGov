//! Holds `gpu_memory_allocate` to the calls of
//! [`GPU_MEMORY_LIMITS_CAPTURE`] on the reference console.
//!
//! Facts: `lv1.gpu.gpu_memory_allocate.7`,
//! `lv1.gpu.gpu_memory_allocate.8`, `lv1.gpu.gpu_memory_allocate.9`.

use super::tests::{opened, run, FAILED};
use cellgov_ps3_abi::lv1::gpu::GPU_MEMORY_LIMITS_CAPTURE;
use cellgov_ps3_abi::lv2::errno::CELL_ENOMEM;

/// The doublewords of one record: r3 to r7 of the hypercall, then r3, the
/// handle and the address that the kernel gave the probe.
const RECORD_WORDS: usize = 8;

/// The calls that the probe sent.
const CALLS: usize = 12;

/// One call of the probe.
struct ConsoleCall {
    amounts: [u64; 5],
    r3: u64,
    handle: u64,
}

fn console_calls() -> Vec<ConsoleCall> {
    let path = cellgov_micro_suite::required_capture!(GPU_MEMORY_LIMITS_CAPTURE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    assert_eq!(payload.len(), CALLS * RECORD_WORDS * 8);
    let words: Vec<_> = payload
        .as_chunks::<8>()
        .0
        .iter()
        .map(|word| u64::from_be_bytes(*word))
        .collect();
    words
        .as_chunks::<RECORD_WORDS>()
        .0
        .iter()
        .map(|&[size, r4, r5, r6, r7, r3, handle, _]| ConsoleCall {
            amounts: [size, r4, r5, r6, r7],
            r3,
            handle,
        })
        .collect()
}

#[test]
fn a_games_allocations_are_accepted_and_refused_as_on_the_console() {
    let mut state = opened();
    // The probe's first handle is that of slot 1: an allocation that the
    // probe did not make holds slot 0, and no unit of r4 to r7.
    run(&mut state, [0x10_0000, 0, 0, 0, 0]);
    let mut accepted = 0;
    for ConsoleCall {
        amounts,
        r3,
        handle,
    } in console_calls()
    {
        let answer = run(&mut state, amounts);
        if r3 == 0 {
            accepted += 1;
            assert_eq!((answer.0, answer.1), (0, handle), "{amounts:x?}");
        } else {
            assert_eq!(r3, u64::from(CELL_ENOMEM), "{amounts:x?}");
            assert_eq!(answer, FAILED, "{amounts:x?}");
        }
    }
    assert_eq!(accepted, 2);
}
