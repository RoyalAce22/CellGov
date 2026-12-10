//! The semaphore offset registers of the channel class and the 3D class,
//! held against the reference console.
//!
//! The `rsx_semaphore_offset_classes` probe
//! (`tests/micro/rsx/rsx_semaphore_offset_classes/ppu/main.c`) writes the
//! offset and release methods of both classes by hand into libgcm's
//! command buffer, in both orders, and reads which label took which
//! value. This file lays the same words into guest memory, drains each
//! step with `rsx_advance` and the default handler table, and compares
//! every label with the capture.

use crate::rsx::advance::{rsx_advance, RsxAdvanceStop};
use crate::rsx::method::{
    back_end_semaphore_value_swap, NvMethodTable, NV406E_SEMAPHORE_OFFSET,
    NV406E_SEMAPHORE_RELEASE, NV406E_SET_REFERENCE, NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE,
    NV4097_SET_SEMAPHORE_OFFSET, NV_COUNT_SHIFT,
};
use crate::rsx::{IoMap, RsxCallStack, RsxFifoCursor, RsxSemaphoreOffsets};
use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::rsx::LABEL_STRIDE;
use cellgov_ps3_abi::lv2::rsx::reports::SEMAPHORE_BLOCK_SIZE;
use cellgov_time::GuestTicks;

const FIFO_BASE: u32 = 0x1000;

/// The user labels the probe uses.
const L_3D1: u32 = 90;
const L_CH1: u32 = 91;
const L_CH2: u32 = 92;
const L_3D2: u32 = 93;
const LABELS: [u32; 4] = [L_3D1, L_CH1, L_CH2, L_3D2];

// Frame word indices, from the probe's `ppu/main.c`.
const W_ALLOC_RC: usize = 0;
const W_INIT_RC: usize = 1;
const W_LAST_STEP: usize = 2;
const W_DIST: usize = 3;
const W_FINAL: usize = 31;
const W_DRAIN_SEEN: usize = 35;

/// The first word of step `k`'s record.
fn w_step(k: usize) -> usize {
    7 + 8 * k
}

const STEP_REF_SEEN: usize = 0;
const STEP_DRAIN_SEEN: usize = 1;
const STEP_CH_UNCHANGED: usize = 2;
const STEP_CH_VALUE: usize = 3;
const STEP_3D_UNCHANGED: usize = 4;
const STEP_3D_VALUE: usize = 5;

/// The probe's payload, as big-endian u32 words.
fn console_words() -> Vec<u32> {
    let path =
        cellgov_micro_suite::required_capture!("rsx_semaphore_offset_classes", "cgov_frame.bin");
    cellgov_micro_suite::frame_payload(&path)
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect()
}

/// A command stream of one-argument method words.
#[derive(Default)]
struct Step {
    words: Vec<u32>,
}

impl Step {
    fn method(mut self, method: u16, arg: u32) -> Self {
        self.words.push((1 << NV_COUNT_SHIFT) | u32::from(method));
        self.words.push(arg);
        self
    }

    fn channel_offset(self, label: u32) -> Self {
        self.method(NV406E_SEMAPHORE_OFFSET, label * LABEL_STRIDE)
    }

    fn channel_release(self, value: u32) -> Self {
        self.method(NV406E_SEMAPHORE_RELEASE, value)
    }

    fn d3_offset(self, label: u32) -> Self {
        self.method(NV4097_SET_SEMAPHORE_OFFSET, label * LABEL_STRIDE)
    }

    fn d3_release(self, value: u32) -> Self {
        self.method(NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE, value)
    }

    fn sentinel(self, value: u32) -> Self {
        self.method(NV406E_SET_REFERENCE, value)
    }
}

/// The probe's three steps, word for word.
fn probe_steps() -> [Step; 3] {
    [
        Step::default()
            .d3_offset(L_3D1)
            .channel_offset(L_CH1)
            .d3_release(0x1122_3344)
            .channel_release(0x5B5B_0001)
            .sentinel(0x5E1E_0001),
        Step::default()
            .channel_offset(L_CH2)
            .d3_offset(L_3D2)
            .channel_release(0x5C5C_0002)
            .d3_release(0x5566_7788)
            .sentinel(0x5E1E_0002),
        Step::default()
            .channel_release(0x3C3C_0003)
            .d3_release(0x1D1D_0004)
            .sentinel(0x5E1E_0003),
    ]
}

/// What CellGov holds after each step's drain.
struct StepResult {
    stop: RsxAdvanceStop,
    reference: u32,
    /// The four labels, in `LABELS` order.
    labels: [u32; 4],
}

/// Drains the three steps in order against one set of offset registers.
/// The labels hold the probe's markers before each step, as the PPU sets
/// them, and take CellGov's label writes from that step's drain.
fn drain_steps() -> Vec<StepResult> {
    let steps = probe_steps();
    let words: Vec<u32> = steps.iter().flat_map(|s| s.words.iter().copied()).collect();
    let mut memory = GuestMemory::new(0x4000);
    let range = ByteRange::new(GuestAddr::new(u64::from(FIFO_BASE)), words.len() as u64 * 4)
        .expect("stream range");
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_be_bytes()).collect();
    memory.apply_commit(range, &bytes).expect("stream commit");

    let table = NvMethodTable::with_default_handlers();
    let mut cursor = RsxFifoCursor::new();
    cursor.set_get(FIFO_BASE);
    let mut sem_offsets = RsxSemaphoreOffsets::default();
    let mut call_stack = RsxCallStack::new();
    let mut labels = [0xD000_0000u32; 4];
    let mut end = FIFO_BASE;

    let mut results = Vec::new();
    for (k, step) in steps.iter().enumerate() {
        match k {
            0 => {
                labels[0] = 0xB100_0001;
                labels[1] = 0xB100_0002;
            }
            1 => {
                labels[2] = 0xB200_0001;
                labels[3] = 0xB200_0002;
            }
            _ => {
                labels[2] = 0xB300_0001;
                labels[3] = 0xB300_0002;
            }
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
                let at = LABELS
                    .iter()
                    .position(|&l| l * LABEL_STRIDE == *offset)
                    .expect("a release lands in a label the probe uses");
                labels[at] = *value;
            }
        }
        results.push(StepResult {
            stop: outcome.stop,
            reference: cursor.current_reference(),
            labels,
        });
    }
    results
}

#[test]
fn the_console_ran_every_step_and_drained_each_one() {
    let words = console_words();
    assert_eq!(words[W_ALLOC_RC], 0, "sysMemoryAllocate");
    assert_eq!(words[W_INIT_RC], 0, "rsxInit");
    assert_eq!(words[W_LAST_STEP], 3, "the console reached all three steps");
    for k in 0..3 {
        assert_eq!(
            words[w_step(k) + STEP_REF_SEEN],
            0,
            "step {k} sentinel on the console"
        );
        assert_eq!(
            words[w_step(k) + STEP_DRAIN_SEEN],
            0,
            "step {k} drain on the console"
        );
    }
    assert_eq!(words[W_DRAIN_SEEN], 0, "final drain on the console");
}

#[test]
fn every_offset_the_probe_sets_is_aligned_and_inside_the_semaphore_block() {
    let words = console_words();
    for (i, &label) in LABELS.iter().enumerate() {
        let offset = label * LABEL_STRIDE;
        assert_eq!(words[W_DIST + i], offset, "label {label} on the console");
        assert_eq!(offset % 16, 0, "label {label} aligned");
        assert!(
            (offset as usize) + 16 <= SEMAPHORE_BLOCK_SIZE,
            "label {label}"
        );
    }
}

#[test]
fn each_class_releases_at_the_offset_it_set_as_on_the_console() {
    let words = console_words();
    let results = drain_steps();
    assert_eq!(results.len(), 3);
    for (k, r) in results.iter().enumerate() {
        assert_eq!(r.stop, RsxAdvanceStop::Reached, "step {k}");
        let (ch, d3) = if k == 0 { (1, 0) } else { (2, 3) };
        assert_eq!(
            r.labels[ch],
            words[w_step(k) + STEP_CH_VALUE],
            "step {k} channel"
        );
        assert_eq!(
            r.labels[d3],
            words[w_step(k) + STEP_3D_VALUE],
            "step {k} 3D"
        );
        assert_eq!(
            words[w_step(k) + STEP_CH_UNCHANGED],
            0,
            "step {k} channel moved"
        );
        assert_eq!(words[w_step(k) + STEP_3D_UNCHANGED], 0, "step {k} 3D moved");
    }
    let last = &results[2];
    for (i, &value) in last.labels.iter().enumerate() {
        assert_eq!(
            value,
            words[W_FINAL + i],
            "label {} after the last step",
            LABELS[i]
        );
    }
}

#[test]
fn the_offset_registers_persist_across_flushes_as_on_the_console() {
    // Step 3 sends a release of each class and no offset method. The
    // console landed the channel release at the channel offset of step 2
    // and the 3D release at the 3D offset of step 2.
    let words = console_words();
    let results = drain_steps();
    assert_eq!(words[w_step(2) + STEP_CH_VALUE], 0x3C3C_0003);
    assert_eq!(
        words[w_step(2) + STEP_3D_VALUE],
        back_end_semaphore_value_swap(0x1D1D_0004)
    );
    assert_eq!(results[2].labels[2], 0x3C3C_0003);
    assert_eq!(
        results[2].labels[3],
        back_end_semaphore_value_swap(0x1D1D_0004)
    );
}

#[test]
fn the_3d_release_lands_byte_swapped_and_the_channel_release_verbatim_as_on_the_console() {
    let words = console_words();
    assert_eq!(words[w_step(0) + STEP_CH_VALUE], 0x5B5B_0001);
    assert_eq!(
        words[w_step(0) + STEP_3D_VALUE],
        back_end_semaphore_value_swap(0x1122_3344)
    );
    assert_eq!(words[w_step(1) + STEP_CH_VALUE], 0x5C5C_0002);
    assert_eq!(
        words[w_step(1) + STEP_3D_VALUE],
        back_end_semaphore_value_swap(0x5566_7788)
    );
}

#[test]
fn each_drained_step_leaves_its_sentinel_in_the_reference_register() {
    let results = drain_steps();
    for (k, r) in results.iter().enumerate() {
        assert_eq!(r.reference, 0x5E1E_0001 + k as u32, "step {k}");
    }
}
