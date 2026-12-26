use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::*;
use crate::answer::HypercallDisposition;
use crate::group::interrupt::pause::PausedThread;
use crate::{
    EventReceivePort, IrqStateBitmapKey, IrqStateBitmapRegistration, RunningThread,
    GPU_LV1_AREA_BASE,
};
use cellgov_effects::Effect;
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::lv1::call::{
    GPU_ATTRIBUTE, GPU_CONTEXT_ALLOCATE, GPU_CONTEXT_ATTRIBUTE, GPU_CONTEXT_FREE, GPU_CONTEXT_INTR,
};
use cellgov_ps3_abi::lv1::gpu::GPU_DRIVER_INFO_CAPTURE;
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;

/// The tick of each call of a [`Machine`].
const CALL_TICK: u64 = 49_263;

/// 1331330 time base ticks of 40 guest ticks each.
const PERIOD_TICKS: u64 = 53_253_200;

/// The outlet of the first context.
const OUTLET: u64 = 28;

/// The kernel's MSR at its idle `pause`: SF, EE, IR, DR and RI.
const KERNEL_MSR: u64 = 0x8000_0000_0000_8032;

pub(super) fn block(slot: u64) -> u64 {
    GPU_LV1_AREA_BASE + slot * 0x4000
}

/// A machine with a context for each of the system modes `modes`.
pub(super) fn machine(modes: &[u64]) -> Machine {
    let mut machine = Machine::with_memory();
    for &mode in modes {
        let context = [0x5A5A_5A5A, mode];
        assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    }
    machine
}

pub(super) fn store(machine: &mut Machine, at: u64, bytes: &[u8]) {
    let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).expect("range");
    machine.mem.apply_commit(range, bytes).expect("a store");
}

fn next(machine: &Machine) -> Option<u64> {
    let gpu = machine.hv.groups().gpu();
    gpu.next_display_event().map(GuestTicks::raw)
}

/// Raises the event that is due, and commits its writes.
pub(super) fn raise(
    machine: &mut Machine,
    time_base: u64,
) -> Result<DeviceInterruptAnswer, HypercallRefusal> {
    let event = DisplayEvent {
        unit: UnitId::new(3),
        tick: GuestTicks::new(next(machine).expect("a running clock")),
        time_base,
    };
    let msrs = SavedMsrs([None, Some(KERNEL_MSR)]);
    let interrupt = machine.hv.groups().interrupt();
    let paused = interrupt.paused().thread(1).is_some();
    let running = RunningThreads([
        None,
        (!paused).then_some(RunningThread {
            pc: 0x8000_0000_0000_1000,
            msr: KERNEL_MSR,
            decrementer: 0x1000,
        }),
    ]);
    let answer = machine
        .hv
        .raise_display_event(&event, &machine.mem, &msrs, &running)?;
    for effect in &answer.effects {
        let Effect::SharedWriteIntent { range, bytes, .. } = effect else {
            panic!("not a write: {effect:?}");
        };
        machine
            .mem
            .apply_commit(*range, bytes.bytes())
            .expect("commit");
    }
    Ok(answer)
}

#[test]
fn the_clock_runs_from_the_first_context_to_the_free_of_the_last_one() {
    let mut machine = machine(&[0x820]);
    let first = CALL_TICK + PERIOD_TICKS;
    assert_eq!(next(&machine), Some(first));
    raise(&mut machine, 0).expect("the event");
    assert_eq!(next(&machine), Some(first + PERIOD_TICKS));
    let context = [0x5A5A_5A5A, 0x200];
    assert_eq!(machine.call(GPU_CONTEXT_ALLOCATE, &context), 0);
    assert_eq!(next(&machine), Some(first + PERIOD_TICKS));
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT]), 0);
    assert_eq!(next(&machine), Some(first + PERIOD_TICKS));
    assert_eq!(machine.call(GPU_CONTEXT_FREE, &[FIRST_CONTEXT ^ 1]), 0);
    assert_eq!(next(&machine), None);
}

#[test]
fn four_events_leave_the_head_blocks_and_the_causes_of_the_console() {
    // The capture read the block after four events. The 4.93 kernel had stored
    // the cause mask, and libgcm had set the two flip status words.
    const HEADS: u64 = 0x10B0;
    const HEADS_WORDS: u64 = 0x90 / 4;
    let path = cellgov_micro_suite::required_capture!(GPU_DRIVER_INFO_CAPTURE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let console = |at: u64, count: u64| -> Vec<u32> {
        let bytes = &payload[0x1100 + at as usize..][..count as usize * 4];
        let words = bytes.as_chunks::<4>().0.iter();
        words.map(|&word| u32::from_be_bytes(word)).collect()
    };
    // The console's game has the context in slot 1.
    let mut machine = machine(&[0x820, 0x200]);
    let game = FIRST_CONTEXT ^ 1;
    for word in [0, 1] {
        let flip = [game, 0x10A, word, 0, 0x8000_0000];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &flip), 0);
    }
    let mask = console(0x12C0, 1)[0];
    store(&mut machine, block(1) + 0x12C0, &mask.to_be_bytes());
    let time = console(0x1134, 1)[0];
    let time = u64::from(time) << 32 | u64::from(console(0x1114, 1)[0]);
    for _ in 0..4 {
        let answer = raise(&mut machine, time).expect("the event");
        assert!(answer.resumed.is_empty() && answer.interrupted.is_empty());
    }
    let words = machine.words(block(1) + HEADS, HEADS_WORDS);
    assert_eq!(words, console(HEADS, HEADS_WORDS));
    let causes = machine.words(block(1) + 0x12BC, 2);
    assert_eq!(causes, console(0x12BC, 2));
    // The mask holds no bit of the cause, so lv1 signals no outlet.
    let ports = machine.hv.groups().interrupt().ports();
    assert!(!ports.is_pending(OUTLET + 1));
}

/// - [OFW-4.93 lv1 a:0x2C62F4-0x2C6314] reads the time base of the interrupt.
/// - [OFW-4.93 lv1 a:0x224CA4-0x224CB0] stores it, and the field before it.
#[test]
fn an_event_stores_the_time_base_of_its_tick_and_never_an_earlier_one() {
    const LATER_READ: u64 = 0x5_6789_ABCD;
    let mut machine = machine(&[0x200]);
    // Each row: the time base that a unit read before, and the stored one.
    let first = (CALL_TICK + PERIOD_TICKS) / 40;
    let rows = [(0, first), (0, first + 1_331_330), (LATER_READ, LATER_READ)];
    for (read, stored) in rows {
        store(&mut machine, block(0) + 0x1130, &1_u32.to_be_bytes());
        raise(&mut machine, read).expect("the event");
        let low = machine.words(block(0) + 0x1114, 1)[0];
        let field_and_high = machine.words(block(0) + 0x1130, 2);
        assert_eq!(field_and_high, [0, (stored >> 32) as u32], "{stored:#x}");
        assert_eq!(low, stored as u32, "{stored:#x}");
    }
}

/// - [OFW-4.93 lv1 a:0x224AB0-0x224ACC] clears bit 30 and keeps the others.
/// - [OFW-4.93 lv1 a:0x223124-0x223180] finds the head of the output.
#[test]
fn an_event_clears_the_pending_bit_of_the_head_that_shows_the_driven_output() {
    // Each row: the outputs of the heads, and the words after the event.
    let rows = [
        ([0, 1], [0xC000_0001, 0x8000_0001]),
        ([1, 0], [0x8000_0001, 0xC000_0001]),
        ([1, 1], [0xC000_0001, 0x8000_0001]),
        ([0, 0], [0xC000_0001, 0xC000_0001]),
    ];
    for (outputs, left) in rows {
        let mut machine = machine(&[0x200]);
        for (head, output) in (0..).zip(outputs) {
            assert_eq!(machine.call(GPU_ATTRIBUTE, &[1, head, output]), 0);
        }
        for at in [0x10C0, 0x1100] {
            store(&mut machine, block(0) + at, &0xC000_0001_u32.to_be_bytes());
        }
        raise(&mut machine, 0).expect("the event");
        let words = [0x10C0, 0x1100].map(|at| machine.words(block(0) + at, 1)[0]);
        assert_eq!(words, left, "{outputs:?}");
    }
}

/// - [OFW-4.93 lv1 a:0x212D24-0x212D34] gives and clears the cause word.
/// - [OFW-4.93 lv1 a:0x216738-0x2167A4] tests the mask of each context.
#[test]
fn the_cause_mask_holds_back_the_cause_or_only_the_signal() {
    // Each row: the mode, the mask, the old causes, the new causes and
    // whether lv1 signals the outlet.
    let rows = [
        (0x820, 0, 0x10, 0x10, false),
        (0x820, 0x10, 0x10, 0x10, false),
        (0x820, 2, 0x10, 0x12, true),
        (0x200, 0, 0x10, 0x12, false),
        (0x200, 0x10, 0x10, 0x12, true),
        (0x200, 2, 0, 2, true),
        (0x200, 2, 2, 2, true),
    ];
    for (mode, mask, old, new, signalled) in rows {
        let mut machine = machine(&[mode]);
        let words = [old, mask].map(u32::to_be_bytes).concat();
        store(&mut machine, block(0) + 0x12BC, &words);
        raise(&mut machine, 0).expect("the event");
        let row = format!("{mode:#x} {mask:#x} {old:#x}");
        assert_eq!(machine.words(block(0) + 0x12BC, 1), [new], "{row}");
        let groups = machine.hv.groups();
        let pending = groups.interrupt().ports().is_pending(OUTLET);
        assert_eq!(pending, signalled, "{row}");
        let taken = machine.dispatch(GPU_CONTEXT_INTR, &[FIRST_CONTEXT]);
        let HypercallDisposition::Answered(taken) = taken else {
            panic!("{row}: not answered: {taken:?}");
        };
        let causes = taken.outputs().map(|outputs| outputs[0]);
        assert_eq!(causes, Some(u64::from(new)), "{row}");
        assert_eq!(machine.call(GPU_CONTEXT_INTR, &[FIRST_CONTEXT]), 0);
        assert_eq!(machine.words(block(0) + 0x12BC, 1), [0], "{row}");
    }
}

/// Has thread 1 register a bitmap at `bitmap` and pause, with the outlets
/// of `plugs` connected to its plugs.
fn pause_on(machine: &mut Machine, bitmap: u64, plugs: &[(u64, u8)]) {
    let key = IrqStateBitmapKey {
        ppe_id: game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id"),
        thread: 1,
    };
    let mut changes = vec![
        InterruptChange::BitmapRegistered(IrqStateBitmapRegistration {
            key,
            lpar_address: bitmap,
        }),
        InterruptChange::ThreadPaused(PausedThread {
            thread: 1,
            decrementer_wakes: false,
        }),
    ];
    changes.extend(plugs.iter().map(|&(id, plug)| {
        InterruptChange::OutletPlugConnect(EventReceivePort {
            id,
            connection: Some(key),
            plug,
        })
    }));
    for change in changes {
        machine.hv.apply_change_unchecked(change.into());
    }
}

#[test]
fn an_event_of_two_contexts_wakes_or_interrupts_the_thread_of_their_plugs_once() {
    // No context has the block of slot 2.
    const BITMAP: u64 = GPU_LV1_AREA_BASE + 0xC000 - 0x100;
    // Each row: whether the thread is paused, the threads that the event
    // wakes, and the threads that it interrupts.
    let rows: [(bool, &[u8], &[u8]); 2] = [(false, &[], &[1]), (true, &[1], &[])];
    for (paused, woken, signalled) in rows {
        let mut machine = machine(&[0x200, 0x200]);
        pause_on(&mut machine, BITMAP, &[(OUTLET, 9), (OUTLET + 1, 10)]);
        if !paused {
            let woken = InterruptChange::ThreadWoken(1);
            machine.hv.apply_change_unchecked(woken.into());
        }
        store(
            &mut machine,
            BITMAP + IRQ_MASK_OFFSET,
            &u64::MAX.to_be_bytes(),
        );
        let answer = raise(&mut machine, 0).expect("the event");
        let resumed: Vec<_> = answer.resumed.iter().map(|resume| resume.thread).collect();
        assert_eq!(resumed, woken, "paused: {paused}");
        let interrupted = answer.interrupted.iter();
        let interrupted: Vec<_> = interrupted.map(|interrupt| interrupt.thread).collect();
        assert_eq!(interrupted, signalled, "paused: {paused}");
        // Plugs 9 and 10 are bits 54 and 53.
        assert_eq!(machine.words(BITMAP, 2), [0x0060_0000, 0]);
    }
}

#[test]
fn a_refused_event_changes_no_state_and_names_the_outlet() {
    const UNHELD: u64 = 0x2000;
    let mut machine = machine(&[0x200]);
    pause_on(&mut machine, UNHELD, &[(OUTLET, 9)]);
    let before = machine.hv.groups().clone();
    let refusal = HypercallRefusal::DisplayEvent {
        outlet: OUTLET,
        what: "an event on a plug whose status and mask doublewords CellGov holds no storage for",
    };
    assert_eq!(raise(&mut machine, 0), Err(refusal));
    assert_eq!(refusal.number(), None);
    let text = refusal.to_string();
    assert!(
        text.starts_with("the display event with the irq outlet 28: "),
        "{text}"
    );
    assert_eq!(machine.hv.groups(), &before);
    assert_eq!(machine.hv.refusal(), Some(refusal));
}

#[test]
fn the_clock_s_sync_term_lane_vector_golden() {
    use cellgov_mem::lanes::{contribution, LaneIndex};
    let mut state = GpuState::default();
    let due = |tick| GpuChange::DisplayEventDue(Some(GuestTicks::new(tick)));
    state.apply(due(77));
    let lane = |field, value| contribution(LaneIndex::new(229, 0, field, 0), value);
    assert_eq!(state.sync_term(), lane(0, 1).wrapping_add(lane(1, 77)));
    state.apply(GpuChange::DisplayEventDue(None));
    assert_eq!(state.sync_term(), 0);
}
