//! Checks the 4.93 kernel's six enable calls against the console capture
//! `spu_dma_contention`, whose last SPU thread group ran on six SPUs at
//! once. Each of those SPUs needs one enable call that succeeded.

use super::tests::{held, request};
use super::*;
use crate::group::spe::id_checks::{hold_type_0_spes, shadow_pages, type_0_calls};

const PROBE: &str = "spu_dma_contention";

/// The probe's SPU thread groups. Group k has k streamers and one thread
/// that measures.
const GROUPS: usize = 6;

/// The most SPU threads that the console ran at the same time.
///
/// The measuring thread of group k writes word 75 + 4k. The word is the
/// time until each streamer wrote its start flag, or all ones when one of
/// them did not start. A streamer runs until the measuring thread stops it.
fn console_threads_at_once() -> usize {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u32> = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|w| u32::from_be_bytes(*w))
        .collect();
    assert_eq!(words.len(), 96, "the payload's words");
    assert_eq!((words[0], words[1]), (0, 0), "no step failed");
    let started = |k: &usize| {
        let wait = words[75 + 4 * k];
        // 0xEEEEEEEE is the probe's fill, which a group that did not run leaves.
        wait != u32::MAX && wait != 0xEEEE_EEEE
    };
    let last = (0..GROUPS).rfind(started).expect("a group that ran");
    last + 1
}

#[test]
fn as_many_enable_calls_succeed_as_the_console_runs_spu_threads_at_once() {
    let at_once = console_threads_at_once();
    let calls = type_0_calls();
    assert_eq!(calls.len(), at_once, "one type 0 SPE for each thread");
    let mut hv = held();
    hold_type_0_spes(&mut hv);
    let storage = shadow_pages();
    for (spu, call) in (0u64..).zip(calls) {
        let d = hv.dispatch_with(&request(call.id, spu), &storage);
        let HypercallDisposition::Answered(answer) = &d else {
            panic!("SPU {spu}: {d:?}");
        };
        assert_eq!(answer.r3, 0, "SPU {spu}");
    }
    assert_eq!(hv.groups().spe().enabled().enabled().len(), at_once);
    let handler = enable_logical_spe_handler("4.93").expect("the 4.93 handler");
    assert_eq!(handler.spus, at_once as u64, "the SPU count of the table");
}
