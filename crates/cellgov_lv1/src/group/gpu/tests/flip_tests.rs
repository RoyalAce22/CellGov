use super::super::display_event::tests::{block, close_mask, pause_on, raise, store, OUTLET};
use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use crate::{HypercallDisposition, HypercallRefusal};
use cellgov_ps3_abi::lv1::call::{
    GPU_ATTRIBUTE, GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE, GPU_CONTEXT_FREE,
    GPU_MEMORY_ALLOCATE,
};
use cellgov_ps3_abi::lv1::gpu::gpu_memory_handle;
use cellgov_ps3_abi::lv2::rsx::driver_info::{DRIVER_QUEUE_SLOTS, HEAD_FLIP_FLAGS_OFFSET};

#[path = "event_due_tests.rs"]
mod event_due;

/// The tick of each call of a [`Machine`].
const CALL_TICK: u64 = 49_263;

/// 1419 time base ticks for each of two lines, with 40 guest ticks each.
const TIMER_TICKS: u64 = 2 * 1419 * 40;

const SECOND_CONTEXT: u64 = FIRST_CONTEXT ^ 1;
const NONE: u32 = u32::MAX;
const REFUSED_R3: u64 = 0xFFFF_FFEF;
const TIME_BASE: u64 = 0x44_D058_8518;

/// The offset of the block of head 1.
const HEAD_1: u64 = 0x10F0;

/// The start of the labels of the context in slot 0. The next slot has its
/// labels 0x10000 bytes later.
const LABELS: u64 = 0x280_8FE0_0000;

/// Where the memory of the context in slot 0 starts in the GPU's local
/// memory.
const MEMORY_0: u32 = 0x10_0000;

/// Where the memory of the context in slot 1 starts.
const MEMORY_1: u32 = 0x20_0000;

/// A machine with two contexts, each with its own memory allocation and a
/// display buffer: buffer 1 at 0x4000 in slot 0, and buffer 2 at 0x8000 in
/// slot 1.
fn flip_machine() -> Machine {
    let mut machine = Machine::with_memory();
    for slot in [1, 2] {
        assert_eq!(machine.call(GPU_MEMORY_ALLOCATE, &[0x10_0000]), 0);
        let context = [gpu_memory_handle(slot), 0x200];
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    }
    let size = 16 << 32 | 16;
    for (context, id, offset) in [(FIRST_CONTEXT, 1, 0x4000), (SECOND_CONTEXT, 2, 0x8000)] {
        let buffer = [context, 0x104, id, size, 64 << 32 | offset];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &buffer), 0);
    }
    machine
}

fn flip_mode(machine: &mut Machine, head: u64, mode: u64) {
    let call = [FIRST_CONTEXT, 0x101, head, mode];
    assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &call), 0);
}

fn flip(machine: &mut Machine, head: u64, name: u64) -> u64 {
    machine.call(GPU_CONTEXT_ATTRIBUTE, &[FIRST_CONTEXT, 0x102, head, name])
}

/// The status word of head 1 in each context.
fn status(machine: &Machine) -> [u32; 2] {
    [0, 1].map(|slot| machine.words(block(slot) + HEAD_1 + 0x10, 1)[0])
}

fn causes(machine: &Machine) -> [u32; 2] {
    [0, 1].map(|slot| machine.words(block(slot) + 0x12BC, 1)[0])
}

/// [OFW-4.93 lv1 a:0x2250D0-0x2250E8] and
/// [OFW-4.93 lv1 a:0x224948-0x224A28] choose the step of each flip mode.
#[test]
fn a_flip_completes_at_the_event_or_the_timer_that_its_mode_names() {
    // Each row: the mode, the r3 of the call, whether the call sets the
    // timer, and whether the display event sets it.
    let rows = [
        (1, 0, true, false),
        (2, 0, false, false),
        (3, REFUSED_R3, false, true),
        (4, REFUSED_R3, false, false),
    ];
    for (mode, r3, in_call, in_event) in rows {
        let mut machine = flip_machine();
        flip_mode(&mut machine, 1, mode);
        // Each context has a bit of its own in its status word, which each
        // step keeps. The word of slot 1 holds the pending bit and the done
        // bit already.
        for (slot, bits) in [(0, 0x11_u32), (1, 0xC000_0012)] {
            let at = block(slot) + HEAD_1 + 0x10;
            store(&mut machine, at, &bits.to_be_bytes());
        }
        let pending = [0x4000_0011, 0xC000_0012];
        assert_eq!(flip(&mut machine, 1, 0x6000), r3, "mode {mode}");
        assert_eq!(status(&machine), pending, "mode {mode}");
        assert_eq!(causes(&machine), [1 << 6; 2], "mode {mode}");
        let timer = |machine: &Machine| {
            let flips = machine.hv.groups().gpu().flips();
            flips.next_timer().map(GuestTicks::raw)
        };
        let end = CALL_TICK + TIMER_TICKS;
        assert_eq!(timer(&machine), in_call.then_some(end), "mode {mode}");
        let mut flip_causes = 1 << 6 | 1 << 4;
        if in_call {
            raise(&mut machine, TIME_BASE).expect("the end of the timer");
        } else {
            let event = machine.hv.groups().gpu().next_display_event();
            let event = event.expect("a running clock").raw();
            raise(&mut machine, TIME_BASE).expect("the display event");
            flip_causes |= 1 << 1;
            let set = in_event.then_some(event + TIMER_TICKS);
            assert_eq!(timer(&machine), set, "mode {mode}");
            if in_event {
                assert_eq!(status(&machine), pending, "mode {mode}");
                raise(&mut machine, TIME_BASE).expect("the end of the timer");
            }
        }
        assert_eq!(timer(&machine), None, "mode {mode}");
        let done = [0x8000_0011, 0x8000_0012];
        assert_eq!(status(&machine), done, "mode {mode}");
        assert_eq!(causes(&machine), [flip_causes; 2], "mode {mode}");
        for slot in [0, 1] {
            let record = machine.words(block(slot) + HEAD_1 + 0x14, 4);
            let offset = MEMORY_0 + 0x6000;
            assert_eq!(record, [offset, NONE, NONE, 0], "mode {mode}");
            let label = machine.words(LABELS + slot * 0x1_0000, 12);
            let pattern = [0x1337_C0D3, 0x1337_BABE, 0x1337_BEEF, 0x1337_F001];
            let labels = [pattern, [0; 4], pattern].concat();
            assert_eq!(label, labels, "mode {mode}");
        }
        // The flip completes once: the next event sets no bit and no timer.
        store(
            &mut machine,
            block(0) + HEAD_1 + 0x10,
            &0x13_u32.to_be_bytes(),
        );
        raise(&mut machine, TIME_BASE).expect("the next event");
        assert_eq!(status(&machine)[0], 0x13, "mode {mode}");
        assert_eq!(timer(&machine), None, "mode {mode}");
    }
}

#[test]
fn a_completed_flip_records_the_time_base() {
    let mut machine = flip_machine();
    assert_eq!(flip(&mut machine, 1, 0), 0);
    raise(&mut machine, TIME_BASE).expect("the event");
    let time = machine.words(block(1) + HEAD_1 + 8, 2);
    assert_eq!(time, [0x44, 0xD058_8518]);
}

/// - [OFW-4.93 lv1 a:0x2110D8-0x2110E0] takes the low words of r5 and r6.
/// - [OFW-4.93 lv1 a:0x212C88-0x212D20] finds the buffer.
/// - [OFW-4.93 lv1 a:0x225040-0x225068] keeps the old offset without one.
#[test]
fn a_flip_shows_the_offset_or_the_buffer_that_r6_names() {
    // Each row: a label, the queued buffer of the second context, r6 of an
    // earlier flip, r6 of the flip and the offset that the completed flip
    // records.
    let in_0 = |offset| Some(MEMORY_0 + offset);
    let in_1 = |offset| Some(MEMORY_1 + offset);
    #[rustfmt::skip]
    let rows = [
        ("an offset", None, None, 0x1234, in_0(0x1234)),
        ("a high word", None, None, 0x1_0000_1234, in_0(0x1234)),
        ("a buffer", None, None, 0x8000_0001, in_0(0x4000)),
        ("a buffer of slot 1", None, None, 0x8000_0102, in_1(0x8000)),
        ("bits outside the two fields", None, None, 0x8001_0011, in_0(0x4000)),
        ("an unset buffer", None, None, 0x8000_0002, None),
        ("a removed buffer", None, None, 0x8000_0003, None),
        ("an id above 7", None, None, 0x8000_0008, None),
        ("a free slot", None, None, 0x8000_0201, None),
        ("no buffer after an offset", None, Some(0x1234), 0x8000_0007, in_0(0x1234)),
        ("the queued buffer", Some(2), None, 0x8000_000F, in_1(0x8000)),
        ("a free slot's queue", Some(2), None, 0x8000_020F, None),
        ("an unset queued buffer", Some(1), None, 0x8000_000F, None),
        ("a queued id above 7", Some(9), None, 0x8000_000F, None),
        ("an empty queue", None, None, 0x8000_000F, None),
    ];
    for (row, queued, earlier, name, offset) in rows {
        let mut machine = flip_machine();
        let buffer = [FIRST_CONTEXT, 0x104, 3, 16 << 32 | 16, 64 << 32 | 0xC000];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &buffer), 0);
        let removal = [FIRST_CONTEXT, 0x105, 3];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &removal), 0);
        if let Some(id) = queued {
            let queue = [SECOND_CONTEXT, 0x103, 1, id];
            assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &queue), 0);
        }
        if let Some(earlier) = earlier {
            assert_eq!(flip(&mut machine, 1, earlier), 0, "{row}");
        }
        assert_eq!(flip(&mut machine, 0x1_0000_0001, name), 0, "{row}");
        assert_eq!(causes(&machine), [1 << 6; 2], "{row}");
        raise(&mut machine, 0).expect("the event");
        let done = status(&machine)[0] & 0x8000_0000 != 0;
        assert_eq!(done, offset.is_some(), "{row}");
        assert_eq!(status(&machine)[0] & 0x4000_0000, 0, "{row}");
        if let Some(offset) = offset {
            let queued_by = queued.map_or(NONE, |_| SECOND_CONTEXT as u32);
            let buffer = queued.map_or(NONE, |id| id as u32);
            let record = machine.words(block(0) + HEAD_1 + 0x14, 3);
            assert_eq!(record, [offset, buffer, queued_by], "{row}");
        }
    }
}

/// - [OFW-4.93 lv1 a:0x2250E0] runs the flip function in the call.
/// - [OFW-4.93 lv1 a:0x224904-0x224ACC] clears the bit for no flip.
#[test]
fn a_mode_1_flip_that_names_no_buffer_leaves_no_pending_bit() {
    let mut machine = flip_machine();
    flip_mode(&mut machine, 1, 1);
    for (slot, word) in [(0, 0x4000_0011_u32), (1, 0x4000_0012)] {
        let at = block(slot) + HEAD_1 + 0x10;
        store(&mut machine, at, &word.to_be_bytes());
    }
    assert_eq!(flip(&mut machine, 1, 0x8000_0007), 0);
    assert_eq!(status(&machine), [0x11, 0x12]);
    assert_eq!(machine.hv.groups().gpu().flips().next_timer(), None);
}

/// [OFW-4.93 lv1 a:0x22470C-0x224820] completes the flip of each head that
/// has a bit in the mask of the timers.
#[test]
fn the_end_of_one_flip_timer_completes_the_flips_of_both_heads() {
    let mut machine = flip_machine();
    // Head 0 gets the driven output before its flip mode.
    assert_eq!(machine.call(GPU_ATTRIBUTE, &[1, 0, 1]), 0);
    // The timer of head 1 starts at the display event. Each call has the
    // same early tick, so the timer of head 0 ends first.
    flip_mode(&mut machine, 1, 3);
    assert_eq!(flip(&mut machine, 1, 0x2000), REFUSED_R3);
    raise(&mut machine, 0).expect("the display event");
    let timer = |machine: &Machine| machine.hv.groups().gpu().flips().next_timer();
    let last = timer(&machine);
    flip_mode(&mut machine, 0, 1);
    assert_eq!(flip(&mut machine, 0, 0x2000), 0);
    assert!(timer(&machine) < last);
    raise(&mut machine, 0).expect("the end of the timer of head 0");
    for head in [0, 1] {
        let at = block(0) + 0x10C0 + head * 0x40;
        assert_eq!(machine.words(at, 1), [0x8000_0000], "head {head}");
        store(&mut machine, at, &[0; 4]);
    }
    assert_eq!(causes(&machine), [0b111_1010; 2]);
    // The end of the other timer finds no flip.
    assert_eq!(timer(&machine), last);
    raise(&mut machine, 0).expect("the end of the timer of head 1");
    assert_eq!(timer(&machine), None);
    assert_eq!(status(&machine)[0], 0);
}

/// [OFW-4.93 lv1 a:0x21392C-0x213994] stores the buffer id with no check.
#[test]
fn a_queued_flip_sets_the_pending_bit_and_the_bit_of_the_buffer() {
    // Each row: r5, r6, r3 and the new status word of the slot.
    let rows = [
        (0, 1, 0, 0x4000_0012),
        (1, 7, 0, 0x4000_0090),
        (7, 31, 0, 0xC000_0010),
        (1, 32, 0, 0x4000_0010),
        (1, 64, 0, 0x4000_0011),
        (0x1_0000_0001, 0x1_0000_0002, 0, 0x4000_0014),
        (8, 1, REFUSED_R3, 0x10),
    ];
    for (head, buffer, r3, word) in rows {
        let mut machine = flip_machine();
        let at = block(1) + 0x10C0 + (head & 7) * 0x40;
        store(&mut machine, at, &0x10_u32.to_be_bytes());
        let queue = [SECOND_CONTEXT, 0x103, head, buffer];
        let row = format!("{head:#x} {buffer:#x}");
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &queue), r3, "{row}");
        assert_eq!(machine.words(at, 1), [word], "{row}");
        assert_eq!(causes(&machine), [0; 2], "{row}");
    }
}

/// [OFW-4.93 lv1 a:0x221F54-0x221F88] runs the function of operation 0x103.
#[test]
fn a_queued_flip_gives_the_flag_words_that_the_console_s_driver_queue_gives() {
    const W_METHODS: usize = 52;
    const METHOD_WORDS: usize = 5;
    const METHODS: usize = DRIVER_QUEUE_SLOTS * 69;
    let path = cellgov_micro_suite::required_capture!("rsx_driver_queue_flags", "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words = payload.as_chunks::<4>().0.iter();
    let words: Vec<u32> = words.map(|&word| u32::from_be_bytes(word)).collect();
    let mut machine = flip_machine();
    let records = words[W_METHODS..][..METHODS * METHOD_WORDS]
        .as_chunks::<METHOD_WORDS>()
        .0
        .iter();
    for (index, record) in records.enumerate() {
        let [head, buffer, before, after] = [0, 1, 2, 3].map(|word| record[word]);
        let at = block(1) + (HEAD_FLIP_FLAGS_OFFSET as u64) + u64::from(head) * 0x40;
        store(&mut machine, at, &before.to_be_bytes());
        let queue = [SECOND_CONTEXT, 0x103, head.into(), buffer.into()];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &queue), 0);
        assert_eq!(machine.words(at, 1), [after], "record {index}");
    }
}

/// [OFW-4.93 lv1 a:0x215960-0x2159A4] stores 0xFF for the freed context.
#[test]
fn the_free_of_a_context_takes_its_flips_out_of_the_queue() {
    let mut machine = flip_machine();
    for (context, head) in [(SECOND_CONTEXT, 1), (FIRST_CONTEXT, 2)] {
        let queue = [context, 0x103, head, 2];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &queue), 0);
    }
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[SECOND_CONTEXT]), 0);
    let queued = machine.hv.groups().gpu().flips().queued;
    let flip = |slot, buffer| GpuQueuedFlip { slot, buffer };
    assert_eq!(queued[1], flip(None, 0xFF));
    assert_eq!(queued[2], flip(Some(0), 2));
    let offset = MEMORY_0 + 0x6000;
    assert_eq!(flip_and_record(&mut machine), [offset, 0xFF, NONE]);
}

/// Flips head 1 to an offset and gives the first words of the record.
fn flip_and_record(machine: &mut Machine) -> Vec<u32> {
    assert_eq!(flip(machine, 1, 0x6000), 0);
    raise(machine, 0).expect("the event");
    machine.words(block(0) + HEAD_1 + 0x14, 3)
}

#[test]
fn a_flip_signals_the_outlets_of_the_contexts() {
    // No context has the block of slot 2. The mask of the thread holds 0.
    const BITMAP: u64 = 0x1080_0000 + 0xC000 - 0x100;
    // Each row: the flip mode and the r3 of the flip. Mode 4 fails the
    // call after its work [OFW-4.93 lv1 a:0x2250D0-0x2250E8].
    for (mode, r3) in [(2, 0), (4, REFUSED_R3)] {
        let mut machine = flip_machine();
        pause_on(&mut machine, BITMAP, &[(OUTLET, 9), (OUTLET + 1, 10)]);
        flip_mode(&mut machine, 1, mode);
        assert_eq!(flip(&mut machine, 1, 0), r3, "mode {mode}");
        // Plugs 9 and 10 are bits 54 and 53.
        let bits = [0x0060_0000, 0];
        assert_eq!(machine.words(BITMAP, 2), bits, "mode {mode}");
        let ports = machine.hv.groups().interrupt().ports();
        let pending = [OUTLET, OUTLET + 1].map(|id| ports.is_pending(id));
        assert_eq!(pending, [true; 2], "mode {mode}");
    }
}

#[test]
fn a_flip_tests_the_cause_mask_from_before_a_later_store() {
    // [OFW-4.93 lv1 a:0x21678C-0x2167A4] reads the mask at the flip. A step
    // stored 0 to the mask of slot 0 already, and ends after the flip. The store
    // of 0 to the mask of slot 1 came before the flip.
    let mut machine = flip_machine();
    flip_mode(&mut machine, 1, 2);
    close_mask(&mut machine, 0, true);
    close_mask(&mut machine, 1, false);

    assert_eq!(flip(&mut machine, 1, 0), 0);

    let ports = machine.hv.groups().interrupt().ports();
    let pending = [OUTLET, OUTLET + 1].map(|id| ports.is_pending(id));
    assert_eq!(pending, [true, false]);
}

#[test]
fn a_flip_that_the_model_does_not_answer_is_refused_by_name() {
    let refusal = |machine: &mut Machine, head| {
        let before = machine.hv.groups().clone();
        let request = [FIRST_CONTEXT, 0x102, head, 0];
        let refused = machine.dispatch(GPU_CONTEXT_ATTRIBUTE, &request);
        let HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) = refused
        else {
            panic!("not refused: {refused:?}");
        };
        assert_eq!(machine.hv.groups(), &before);
        what
    };
    let mut checked = flip_machine();
    assert_eq!(checked.call(GPU_ATTRIBUTE, &[2, 1, 1]), 0);
    flip_mode(&mut checked, 1, 1);
    assert_eq!(refusal(&mut checked, 1), FLIP_CHECK.what);
    let mut undriven = flip_machine();
    flip_mode(&mut undriven, 0, 1);
    assert_eq!(refusal(&mut undriven, 0), NO_VIDEO_MODE.what);
    // A new output keeps the length of the timer, and the end of the
    // coupling computes it again.
    assert_eq!(undriven.call(GPU_ATTRIBUTE, &[1, 0, 1]), 0);
    assert_eq!(refusal(&mut undriven, 0), NO_VIDEO_MODE.what);
    assert_eq!(undriven.call(GPU_ATTRIBUTE, &[3, 0]), 0);
    assert_eq!(flip(&mut undriven, 0, 0), 0);
}
