//! The channel's reference and semaphore methods, held against the
//! reference console.
//!
//! The `rsx_channel_semaphore_methods` probe
//! (`tests/micro/rsx/rsx_channel_semaphore_methods/ppu/main.c`) writes
//! command words by hand into libgcm's command buffer in eleven steps.
//! After each flush it polls the reference word or a label, and it reads
//! every label it uses. This file lays the same words into guest memory
//! at the IO offsets the console recorded, drains each step with
//! `rsx_advance` and the default handler table, and compares the labels
//! and the reference with the capture.
//!
//! The `rsx_channel_semaphore_rw_select` probe sends a read-write select
//! and then methods in later flushes. The same replay holds CellGov to
//! that capture.

use super::*;
use crate::rsx::method::{
    CONTEXT_DMA_REPORT_LOCATION_LOCAL as DMA_REPORT_LOCAL,
    CONTEXT_DMA_SEMAPHORE_R as DMA_SEMAPHORE_R, CONTEXT_DMA_SEMAPHORE_RW as DMA_SEMAPHORE_RW,
    GCM_DRIVER_QUEUE, NV406E_SEMAPHORE_ACQUIRE, NV406E_SEMAPHORE_OFFSET, NV406E_SEMAPHORE_RELEASE,
    NV406E_SET_CONTEXT_DMA_SEMAPHORE, NV406E_SET_REFERENCE,
    NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE, NV4097_NO_OPERATION, NV4097_SET_SEMAPHORE_OFFSET,
    NV_COUNT_SHIFT, NV_FLAG_RETURN,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::rsx::LABEL_STRIDE;

/// The IO offset of the probe's first command word. The console recorded
/// the end of step 9 at 0x1438, and steps 1 to 9 hold 38 words.
const FIFO_BASE: u32 = 0x13A0;

/// The user label indices the probe uses, in its snapshot order.
const LABEL_INDEX: [u32; 13] = [69, 70, 71, 72, 73, 74, 75, 76, 77, 78, 79, 80, 81];

const LI_BELOW: usize = 0;
const LI_A: usize = 1;
const LI_MID: usize = 2;
const LI_B: usize = 3;
const LI_ABOVE: usize = 4;
const LI_PERSIST: usize = 5;
const LI_ZERO: usize = 6;
const LI_ONE: usize = 7;
const LI_ONES: usize = 8;
const LI_BYTES: usize = 9;
const LI_ACQ: usize = 10;
const LI_REL: usize = 11;
const LI_RW: usize = 12;

/// The step whose read-write select the console stops executing after.
const STEP_RW_SELECT: usize = 10;

// Frame word indices, from the probe's `ppu/slots.h`.
const W_RSXINIT_RC: usize = 0;
const W_ALLOC_RC: usize = 1;
const W_LAST_STEP: usize = 3;
const W_LABEL_DIST_BASE: usize = 8;
const W_C16_PUT: usize = 23;
const W_C16_GET: usize = 24;
const W_C16_REF: usize = 25;
const W_C16_IOOFF: usize = 26;
const W_C11_ACQ_READBACK: usize = 27;
const W_C11_ACQ_HDR_OFF: usize = 28;
const W_C11_AFTER_ARG_OFF: usize = 29;
const W_C11_REF_SEEN: usize = 30;
const W_C11_REF_WORD: usize = 31;
const W_C11_GET: usize = 35;
const W_C11_PUT: usize = 36;
const W_C4_REF_WORD: usize = 40;
const W_C4_GET_AFTER: usize = 42;
const W_C4_PUT_AFTER: usize = 43;
const W_CLEANUP_RAN: usize = 48;
const W_STEP_BASE: usize = 53;
const W_SNAP_BASE: usize = 86;

fn w_step_seen(k: usize) -> usize {
    W_STEP_BASE + 3 * k
}

fn w_step_word(k: usize) -> usize {
    W_STEP_BASE + 3 * k + 1
}

/// The snapshot after step `k` (0-based); the probe takes one after each
/// of its steps 3 to 11.
fn w_snap(k: usize, li: usize) -> usize {
    W_SNAP_BASE + LABEL_INDEX.len() * (k - 2) + li
}

const PROBE: &str = "rsx_channel_semaphore_methods";

/// The probe's payload, as big-endian u32 words.
///
/// # Panics
///
/// Panics when the probe has no capture under the reference profile.
fn console_words() -> Vec<u32> {
    let path = cellgov_micro_suite::reference_capture!(PROBE, "cgov_frame.bin")
        .unwrap_or_else(|| panic!("{PROBE}: no capture under the reference profile"));
    cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect()
}

fn hdr(method: u16, count: u32) -> u32 {
    (count << NV_COUNT_SHIFT) | method as u32
}

/// One probe step: the PPU's label stores before it, then its command
/// words up to the flush.
struct Step {
    ppu_stores: Vec<(usize, u32)>,
    words: Vec<u32>,
}

impl Step {
    fn new(ppu_stores: &[(usize, u32)]) -> Self {
        Self {
            ppu_stores: ppu_stores.to_vec(),
            words: Vec::new(),
        }
    }

    fn method(mut self, method: u16, arg: u32) -> Self {
        self.words.push(hdr(method, 1));
        self.words.push(arg);
        self
    }

    fn offset(self, li: usize) -> Self {
        self.method(NV406E_SEMAPHORE_OFFSET, LABEL_INDEX[li] * LABEL_STRIDE)
    }

    fn release(self, value: u32) -> Self {
        self.method(NV406E_SEMAPHORE_RELEASE, value)
    }

    fn set_ref(self, value: u32) -> Self {
        self.method(NV406E_SET_REFERENCE, value)
    }

    fn select(self, handle: u32) -> Self {
        self.method(NV406E_SET_CONTEXT_DMA_SEMAPHORE, handle)
    }
}

/// The probe's eleven steps, word for word.
fn probe_steps() -> Vec<Step> {
    vec![
        Step::new(&[]).set_ref(0x1234_5678),
        Step::new(&[]).set_ref(0x8765_4321),
        Step::new(&[]).select(DMA_SEMAPHORE_R).set_ref(0xC0DE_0003),
        Step::new(&[
            (LI_BELOW, 0xB100_0001),
            (LI_A, 0xB100_0002),
            (LI_MID, 0xB100_0003),
            (LI_B, 0xB100_0004),
            (LI_ABOVE, 0xB100_0005),
        ])
        .offset(LI_A)
        .release(0x5A00_0001)
        .offset(LI_B)
        .release(0x5B00_0002),
        Step::new(&[(LI_PERSIST, 0xB100_0006)])
            .offset(LI_PERSIST)
            .release(0x6000_0001)
            .release(0x6000_0002),
        Step::new(&[(LI_ZERO, 0x7777_7777)])
            .offset(LI_ZERO)
            .release(0),
        Step::new(&[(LI_ONE, 0x8888_8888)])
            .offset(LI_ONE)
            .release(1),
        Step::new(&[(LI_ONES, 0x9999_9999)])
            .offset(LI_ONES)
            .release(0xFFFF_FFFF),
        Step::new(&[(LI_BYTES, 0xA0A0_A0A0)])
            .offset(LI_BYTES)
            .release(0x1A2B_3C4D),
        Step::new(&[(LI_ACQ, 0x1111_1111), (LI_REL, 0xBBBB_BBBB)])
            .offset(LI_ACQ)
            .method(NV406E_SEMAPHORE_ACQUIRE, 0x1111_1111)
            .offset(LI_REL)
            .release(0xB0B0_B001)
            .set_ref(0xC0DE_0011),
        Step::new(&[(LI_RW, 0xDDDD_DDDD)])
            .select(DMA_SEMAPHORE_RW)
            .offset(LI_RW)
            .release(0x4D4D_0004)
            .set_ref(0xC0DE_0004),
    ]
}

/// What CellGov holds after each step's drain.
struct StepResult {
    outcome: RsxAdvanceOutcome,
    put: u32,
    get: u32,
    reference: u32,
    labels: [u32; 13],
}

/// Drains every step in order. The labels start as the probe leaves them
/// (`0xd0000000 | index`), take the PPU's stores before each step, then
/// take CellGov's label writes from that step's drain.
fn drain_steps(steps: &[Step]) -> Vec<StepResult> {
    drain_steps_with(steps, &[])
}

/// [`drain_steps`], with each `(io_offset, word)` of `extra` laid into
/// guest memory first.
fn drain_steps_with(steps: &[Step], extra: &[(u32, u32)]) -> Vec<StepResult> {
    let words: Vec<u32> = steps.iter().flat_map(|s| s.words.iter().copied()).collect();
    let mut memory = GuestMemory::new(0x4000);
    for &(at, word) in extra {
        let range = ByteRange::new(GuestAddr::new(at as u64), 4).unwrap();
        memory.apply_commit(range, &word.to_be_bytes()).unwrap();
    }
    let range = ByteRange::new(GuestAddr::new(FIFO_BASE as u64), words.len() as u64 * 4).unwrap();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    memory.apply_commit(range, &bytes).unwrap();

    let table = NvMethodTable::with_default_handlers();
    let mut cursor = RsxFifoCursor::new();
    cursor.set_get(FIFO_BASE);
    let mut sem_offsets = RsxSemaphoreOffsets::default();
    let mut call_stack = RsxCallStack::new();
    let mut labels = LABEL_INDEX.map(|i| 0xD000_0000 | i);
    let mut end = FIFO_BASE;

    let mut results = Vec::new();
    for step in steps {
        for &(li, value) in &step.ppu_stores {
            labels[li] = value;
        }
        end += 4 * step.words.len() as u32;
        cursor.set_put(end);
        let mut emitted: Vec<Effect> = Vec::new();
        let outcome = rsx_advance(
            &memory,
            &IoMap::IDENTITY,
            &mut cursor,
            &mut sem_offsets,
            0,
            &mut call_stack,
            &table,
            &mut emitted,
            GuestTicks::ZERO,
        );
        for e in &emitted {
            if let Effect::RsxLabelWrite { offset, value } = e {
                let li = LABEL_INDEX
                    .iter()
                    .position(|&i| i * LABEL_STRIDE == *offset)
                    .expect("a release lands in a label the probe uses");
                labels[li] = *value;
            }
        }
        results.push(StepResult {
            outcome,
            put: cursor.put(),
            get: cursor.get(),
            reference: cursor.current_reference(),
            labels,
        });
    }
    results
}

#[test]
fn every_step_before_the_read_write_select_drains_as_on_the_console() {
    let words = console_words();
    assert_eq!(words[W_ALLOC_RC], 0, "sysMemoryAllocate");
    assert_eq!(words[W_RSXINIT_RC], 0, "rsxInit");
    assert_eq!(
        words[W_LAST_STEP], 11,
        "the console reached all eleven steps"
    );
    assert_eq!(words[W_CLEANUP_RAN], 0, "no acquire was left pending");
    let results = drain_steps(&probe_steps());
    assert_eq!(results.len(), 11);
    for (k, r) in results.iter().enumerate().take(STEP_RW_SELECT) {
        assert_eq!(words[w_step_seen(k)], 0, "step {k} seen on the console");
        assert_eq!(r.outcome.stop, RsxAdvanceStop::Reached, "step {k}");
    }
}

#[test]
fn step_1_built_with_the_count_at_bit_18_sets_the_reference_the_console_polled() {
    // The probe builds each header as `count << 18 | method` and names the
    // channel methods as the ps3dev image's `rsx/nv40.h` does. On the
    // console, steps 1 to 10 landed: the references of 0x50 and the
    // releases of 0x6C at the offsets of 0x64. Step 11's release and
    // reference did not land. 0x68 is `nv40.h`'s acquire; the capture
    // shows only that the stream went on past it.
    let words = console_words();
    assert_eq!(NV_COUNT_SHIFT, 18);
    assert_eq!(NV406E_SET_REFERENCE, 0x0050);
    assert_eq!(NV406E_SEMAPHORE_OFFSET, 0x0064);
    assert_eq!(NV406E_SEMAPHORE_ACQUIRE, 0x0068);
    assert_eq!(NV406E_SEMAPHORE_RELEASE, 0x006C);
    let step = Step {
        ppu_stores: Vec::new(),
        words: vec![(1 << 18) | 0x0050, 0x1234_5678],
    };
    let results = drain_steps(&[step]);
    assert_eq!(results[0].outcome.stop, RsxAdvanceStop::Reached);
    assert_eq!(results[0].outcome.methods_unknown, 0);
    assert_eq!(results[0].reference, words[w_step_word(0)]);
}

#[test]
fn the_reference_after_each_set_reference_is_the_word_the_console_polled() {
    let words = console_words();
    let results = drain_steps(&probe_steps());
    for k in 0..3 {
        assert_eq!(results[k].reference, words[w_step_word(k)], "step {k}");
    }
    // Steps 4 to 9 hold releases and no set reference: the reference
    // stays as step 3 set it.
    assert_eq!(results[8].reference, words[W_C16_REF], "after step 9");
    assert_eq!(words[W_C11_REF_SEEN], 0, "the reference behind the acquire");
    assert_eq!(results[9].reference, words[W_C11_REF_WORD]);
}

#[test]
fn every_label_before_the_read_write_select_holds_what_the_console_read() {
    // The console read every label after each of steps 3 to 10: releases
    // land verbatim, the offset persists past a release, and neighbours
    // keep the PPU's markers.
    let words = console_words();
    let results = drain_steps(&probe_steps());
    for (k, r) in results.iter().enumerate().take(STEP_RW_SELECT).skip(2) {
        for (li, &value) in r.labels.iter().enumerate() {
            assert_eq!(value, words[w_snap(k, li)], "step {k} label {li}");
        }
    }
    assert_eq!(words[W_C11_ACQ_READBACK], results[9].labels[LI_ACQ]);
}

#[test]
fn the_stream_ends_at_the_io_offsets_the_console_recorded() {
    let words = console_words();
    let steps = probe_steps();
    let results = drain_steps(&steps);
    let checks = [
        (8, W_C16_IOOFF, W_C16_PUT, W_C16_GET),
        (9, W_C11_PUT, W_C11_PUT, W_C11_GET),
        (10, W_C4_PUT_AFTER, W_C4_PUT_AFTER, W_C4_GET_AFTER),
    ];
    for (k, end, put, get) in checks {
        assert_eq!(results[k].put, words[end], "step {k} end");
        assert_eq!(results[k].put, words[put], "step {k} put");
        assert_eq!(results[k].get, words[get], "step {k} get");
    }
    // Step 10 opens with a two-word offset method, then the acquire.
    assert_eq!(words[W_C11_ACQ_HDR_OFF], results[8].put + 8);
    assert_eq!(words[W_C11_AFTER_ARG_OFF], results[8].put + 16);
}

#[test]
fn each_label_lies_its_index_times_the_stride_from_label_0() {
    let words = console_words();
    for (li, &index) in LABEL_INDEX.iter().enumerate() {
        assert_eq!(
            words[W_LABEL_DIST_BASE + li],
            index * LABEL_STRIDE,
            "label {index}"
        );
    }
}

#[test]
fn only_the_acquire_is_unknown_and_the_read_write_select_skips_the_three_methods_behind_it() {
    // The console's acquire found its label already at the value, so the
    // capture shows only that the stream went on past it. CellGov
    // registers no handler for the acquire; it counts one unknown method
    // and the drain goes on. Both semaphore DMA selects dispatch.
    let results = drain_steps(&probe_steps());
    let unknown: Vec<u32> = results.iter().map(|r| r.outcome.methods_unknown).collect();
    assert_eq!(unknown, [0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
    let skipped: Vec<u32> = results.iter().map(|r| r.outcome.methods_skipped).collect();
    assert_eq!(skipped, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3]);
}

#[test]
fn no_method_after_the_read_write_select_executes_as_on_the_console() {
    let words = console_words();
    assert_eq!(
        words[w_step_seen(STEP_RW_SELECT)],
        1,
        "the release did not land"
    );
    let results = drain_steps(&probe_steps());
    let r = &results[STEP_RW_SELECT];
    assert_eq!(
        r.get, words[W_C4_GET_AFTER],
        "get reached put on the console"
    );
    assert_eq!(r.reference, words[W_C4_REF_WORD]);
    for (li, &value) in r.labels.iter().enumerate() {
        assert_eq!(value, words[w_snap(STEP_RW_SELECT, li)], "label {li}");
    }
}

/// The payload of `probe`, a probe that sends a read-write select before
/// its later flushes, as big-endian u32 words.
///
/// # Panics
///
/// Panics when the probe has no capture under the reference profile.
fn rw_select_console_words(probe: &str) -> Vec<u32> {
    let path = cellgov_micro_suite::reference_capture!(probe, "cgov_frame.bin")
        .unwrap_or_else(|| panic!("{probe}: no capture under the reference profile"));
    cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect()
}

#[test]
fn a_jump_after_the_read_write_select_does_not_start_the_channel_as_on_the_console() {
    // Steps record five words from w5: 0 when the reference took the
    // step's value, the reference, get, put and the poll count. Step 3
    // jumps over two no-op methods to a SET_REF; w3 is the jump word and
    // w4 its IO offset.
    let words = rw_select_console_words("rsx_channel_rw_select_jump");
    assert_eq!(words.len(), 29);
    assert_eq!([words[0], words[1], words[2]], [0, 0, 4]);
    let jump = Step {
        ppu_stores: Vec::new(),
        words: vec![words[3]],
    }
    .method(NV4097_NO_OPERATION, 0)
    .method(NV4097_NO_OPERATION, 0)
    .set_ref(0x5E1E_0003);
    let steps = vec![
        Step::new(&[]).set_ref(0x5E1E_0001),
        Step::new(&[]).select(DMA_SEMAPHORE_RW).set_ref(0x5E1E_0002),
        jump,
        Step::new(&[]).set_ref(0x5E1E_0004),
    ];
    let results = drain_steps(&steps);
    assert_eq!(results[1].put, words[4], "the jump word's IO offset");
    let landed: Vec<u32> = (0..4).map(|k| words[5 + 5 * k]).collect();
    assert_eq!(landed, [0, 1, 1, 1], "only step 1 landed on the console");
    for (k, r) in results.iter().enumerate() {
        assert_eq!(r.reference, words[5 + 5 * k + 1], "step {k} reference");
        assert_eq!(r.get, words[5 + 5 * k + 2], "step {k} get");
        assert_eq!(r.put, words[5 + 5 * k + 3], "step {k} put");
        assert_eq!(r.outcome.stop, RsxAdvanceStop::Reached, "step {k}");
    }
    // CellGov follows the jump while the channel is stopped, so the two
    // no-ops are never reached. The capture cannot tell a followed jump
    // from a straight run: both end at put.
    let skipped: Vec<u32> = results.iter().map(|r| r.outcome.methods_skipped).collect();
    assert_eq!(skipped, [0, 1, 1, 1]);
    assert_eq!(words[25], 0, "get met put in the final drain");
    assert_eq!([results[3].get, results[3].put], [words[26], words[27]]);
}

#[test]
fn a_flip_after_the_read_write_select_never_completes_as_on_the_console() {
    // Step 3 is libgcm's gcmSetFlip: w21 counts the words it wrote and
    // w22 on hold them. Among them are a driver-queue method, selects of
    // 0x56616661 and of the read-only object, an acquire, a release, a
    // CALL to IO offset 0 and the flip method of head 0. On the console
    // the flip status stays WAITING and get reaches put, so the CALL came
    // back; the replay lays a RETURN at IO offset 0.
    let words = rw_select_console_words("rsx_channel_rw_select_flip");
    assert_eq!(words.len(), 58);
    assert_eq!([words[0], words[1], words[2], words[3]], [0, 0, 0, 3]);
    let count = words[21] as usize;
    assert!(count <= 32, "the probe recorded every word of the flip");
    let flip = Step {
        ppu_stores: Vec::new(),
        words: words[22..22 + count].to_vec(),
    };
    let steps = vec![
        Step::new(&[]).set_ref(0x5E1E_0001),
        Step::new(&[]).select(DMA_SEMAPHORE_RW).set_ref(0x5E1E_0002),
        flip,
    ];
    let results = drain_steps_with(&steps, &[(0, NV_FLAG_RETURN)]);
    let landed: Vec<u32> = (0..2).map(|k| words[4 + 5 * k]).collect();
    assert_eq!(landed, [0, 1], "only step 1 landed on the console");
    for (k, r) in results.iter().enumerate().take(2) {
        assert_eq!(r.reference, words[4 + 5 * k + 1], "step {k} reference");
        assert_eq!(r.get, words[4 + 5 * k + 2], "step {k} get");
        assert_eq!(r.put, words[4 + 5 * k + 3], "step {k} put");
    }
    assert_eq!(words[15], 0, "gcmSetFlip accepted the flip");
    assert_eq!(
        [words[16], words[17]],
        [1, 1],
        "the flip status stayed WAITING"
    );
    let r = &results[2];
    assert_eq!(r.outcome.stop, RsxAdvanceStop::Reached);
    assert_eq!([r.get, r.put], [words[18], words[19]]);
    assert_eq!(r.outcome.methods_dispatched, 0, "no flip method ran");
    assert_eq!(words[54], 0, "get met put in the final drain");
    assert_eq!([r.get, r.put], [words[55], words[56]]);
}

#[test]
fn no_3d_class_or_driver_queue_method_after_the_read_write_select_takes_effect_as_on_the_console() {
    // The probe marks label 70, reads the driver-info sanity words, then
    // flushes four steps. Each step records six words from w6: 0 when
    // its polled word changed, the word before the flush, the word as
    // read, get, put and the poll count. The final drain records get and
    // put at w31 and w32.
    let words = rw_select_console_words("rsx_channel_rw_select_other_classes");
    assert_eq!(words.len(), 34);
    assert_eq!(words[0], 0, "sysMemoryAllocate");
    assert_eq!(words[1], 0, "rsxInit");
    assert_eq!(words[2], 4, "the console reached all four steps");
    assert_eq!(
        [words[4], words[5]],
        [0x211, 1],
        "the driver-info sanity words"
    );
    let steps = vec![
        Step::new(&[(LI_A, words[3])]).set_ref(0x5E1E_0001),
        Step::new(&[]).select(DMA_SEMAPHORE_RW).set_ref(0x5E1E_0002),
        Step::new(&[])
            .method(
                NV4097_SET_SEMAPHORE_OFFSET,
                LABEL_INDEX[LI_A] * LABEL_STRIDE,
            )
            .method(NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE, 0x5E1E_0003),
        Step::new(&[]).method(GCM_DRIVER_QUEUE + 4 * 2, 5),
    ];
    let results = drain_steps(&steps);
    let changed: Vec<u32> = (0..4).map(|k| words[6 + 6 * k]).collect();
    assert_eq!(changed, [0, 1, 1, 1], "only step 1 landed on the console");
    for (k, r) in results.iter().enumerate().take(3) {
        let polled = if k == 2 { r.labels[LI_A] } else { r.reference };
        assert_eq!(polled, words[6 + 6 * k + 2], "step {k} polled word");
    }
    for (k, r) in results.iter().enumerate() {
        assert_eq!(r.get, words[6 + 6 * k + 3], "step {k} get");
        assert_eq!(r.put, words[6 + 6 * k + 4], "step {k} put");
        assert_eq!(r.outcome.stop, RsxAdvanceStop::Reached, "step {k}");
    }
    // The driver-queue method emits no effect, so the head word keeps the
    // value the console read before and after the flush.
    assert_eq!(words[6 + 6 * 3 + 1], words[6 + 6 * 3 + 2]);
    let skipped: Vec<u32> = results.iter().map(|r| r.outcome.methods_skipped).collect();
    assert_eq!(skipped, [0, 1, 2, 1]);
    assert_eq!(words[30], 0, "get met put in the final drain");
    assert_eq!([results[3].get, results[3].put], [words[31], words[32]]);
}

#[test]
fn the_channel_stays_stopped_in_later_flushes_after_the_read_write_select_as_on_the_console() {
    // The probe marks label 69 before step 1, then flushes four steps.
    // Each step records five words from w4: 0 when its method landed,
    // the polled word, get, put and the poll count. The final drain
    // records get and put at w25 and w26.
    let words = rw_select_console_words("rsx_channel_semaphore_rw_select");
    assert_eq!(words.len(), 28);
    assert_eq!(words[0], 0, "sysMemoryAllocate");
    assert_eq!(words[1], 0, "rsxInit");
    assert_eq!(words[2], 4, "the console reached all four steps");
    let steps = vec![
        Step::new(&[(LI_BELOW, words[3])]).set_ref(0x5E1E_0001),
        Step::new(&[]).select(DMA_SEMAPHORE_RW).set_ref(0x5E1E_0002),
        Step::new(&[]).set_ref(0x5E1E_0003),
        Step::new(&[]).offset(LI_BELOW).release(0x5E1E_0004),
    ];
    let results = drain_steps(&steps);
    let landed: Vec<u32> = (0..4).map(|k| words[4 + 5 * k]).collect();
    assert_eq!(landed, [0, 1, 1, 1], "only step 1 landed on the console");
    for (k, r) in results.iter().enumerate() {
        let polled = if k == 3 {
            r.labels[LI_BELOW]
        } else {
            r.reference
        };
        assert_eq!(polled, words[4 + 5 * k + 1], "step {k} polled word");
        assert_eq!(r.get, words[4 + 5 * k + 2], "step {k} get");
        assert_eq!(r.put, words[4 + 5 * k + 3], "step {k} put");
        assert_eq!(r.outcome.stop, RsxAdvanceStop::Reached, "step {k}");
    }
    let skipped: Vec<u32> = results.iter().map(|r| r.outcome.methods_skipped).collect();
    assert_eq!(skipped, [0, 1, 1, 2]);
    assert_eq!(words[24], 0, "get met put in the final drain");
    assert_eq!(results[3].get, words[25]);
    assert_eq!(results[3].put, words[26]);
}

/// The three DMA object handles libgcm keeps in the driver-info block
/// the `lv2_rsx_answers` capture read, as the values the methods that
/// select them are held to.
#[test]
fn the_dma_object_handles_are_the_ones_the_console_keeps_in_the_driver_info_block() {
    // The probe's payload holds the block from 0x1100; the semaphore
    // read-write, semaphore read-only and local report handles sit at
    // block offsets 0x64, 0x68 and 0x6C.
    let words = rw_select_console_words("lv2_rsx_answers");
    let at = (0x1100 + 0x64) / 4;
    assert_eq!(
        words[at..at + 3],
        [DMA_SEMAPHORE_RW, DMA_SEMAPHORE_R, DMA_REPORT_LOCAL]
    );
}
