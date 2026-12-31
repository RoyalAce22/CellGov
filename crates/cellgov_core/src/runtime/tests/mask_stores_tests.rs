//! An event and a call read each mask as it was at their own tick, when a step
//! that ends later stored to it already.
//!
//! Facts: `lv1.interrupt.raise_function.4`, `lv1.interrupt.raise_function.5`.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_lv1::MaskStore;
use cellgov_ps3_abi::lv1::gpu::GPU_DRIVER_INFO_CAUSE_MASK;

use super::*;

/// The number of the thread that has no plug and stays behind.
const BEHIND: u8 = 2;

const IRQ_MASK: u64 = BITMAP + IRQ_MASK_OFFSET;

/// The doubleword with the cause mask of the context in slot 0. The cause mask
/// is its high word.
const CAUSE_MASK: u64 = GPU_LV1_AREA_BASE + GPU_DRIVER_INFO_CAUSE_MASK as u64;

/// The cause of a display event of head 1, in the high word.
const HEAD_1: u64 = 1 << 33;

fn doubleword(at: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(at), 8).expect("a doubleword")
}

fn put(rt: &mut Runtime, at: u64, value: u64) {
    let landed = rt.memory.apply_commit(doubleword(at), &value.to_be_bytes());
    landed.expect("a mask");
}

/// A runtime in which thread 1 waits in a `pause` with no deadline. Each mask
/// lets the display event wake it. Returns the runtime and its time.
fn paused() -> (Runtime, u64) {
    let mut rt = runtime_with_context(PLUG_BIT);
    cellgov_lv1::install_gpu_memory(&mut rt.memory, "4.93").expect("the GPU's memory");
    put(&mut rt, CAUSE_MASK, HEAD_1);
    let script = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(200)];
    let seen = register(&mut rt, 1, script, None);
    // The decrementer stays positive.
    seen.borrow_mut().decrementer = u32::MAX >> 1;
    step(&mut rt);
    let start = rt.time().raw();
    (rt, start)
}

fn is_paused(rt: &Runtime) -> bool {
    let interrupt = rt.hypervisor().groups().interrupt();
    interrupt.paused().thread(1).is_some()
}

#[test]
fn a_display_event_tests_each_mask_of_its_own_tick() {
    const EVENT: u64 = 10;
    // Each row: the tick at which the step of the store ends, the ticks of the
    // first step of a third thread, whether the mask lets the event through
    // before the store, and whether the event wakes thread 1. The store changes
    // that bit. A store of the event's own tick comes first. The console has no
    // order for that case, because only CellGov's step costs give one tick.
    let rows = [
        (20, None, true, true),
        (20, None, false, false),
        (20, Some(1), true, true),
        (20, Some(1), false, false),
        (20, Some(15), true, true),
        (EVENT, None, true, false),
        (EVENT, Some(1), false, true),
        (5, None, true, false),
        (5, Some(1), false, true),
    ];
    for (address, bit) in [(IRQ_MASK, PLUG_BIT), (CAUSE_MASK, HEAD_1)] {
        for (end, behind, open, wakes) in rows {
            let row = format!("{address:#x}: end {end}, behind {behind:?}, open {open}");
            let (mut rt, start) = paused();
            let [before, after] = if open { [bit, 0] } else { [0, bit] };
            put(&mut rt, address, before);
            set_due(&mut rt, start + EVENT);
            let store = Step::Store(end, address, after);
            register(&mut rt, 0, vec![store, Step::Idle(200)], None);
            if let Some(ticks) = behind {
                let script = vec![Step::Idle(ticks), Step::Idle(200)];
                register(&mut rt, BEHIND, script, None);
            }
            for _ in 0..STEP_CAP {
                if next_event(&rt) != Some(start + EVENT) {
                    break;
                }
                step(&mut rt);
            }

            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
            assert_eq!(next_event(&rt), Some(start + EVENT + PERIOD), "{row}");
            assert_eq!(is_paused(&rt), !wakes, "{row}");
            let stored = rt.memory.read(doubleword(address)).expect("the mask");
            assert_eq!(stored.as_ref(), after.to_be_bytes(), "{row}");
        }
    }
}

#[test]
fn the_interrupt_of_a_running_thread_tests_the_mask_of_its_take() {
    // lv1's handler runs on the interrupted thread. So it reads the mask after
    // each store that comes before the address of the interrupt [PPC-Book2 p:8 s:1.7.1].
    // Fact: `lv1.dispatch.external_interrupt_handler.7`.
    //
    // The event comes at 10, inside the step of thread 1 that ends at 20. Each
    // row: the thread that stores to the mask, the tick at which the step of the
    // store ends, and whether the take comes after the store.
    for (storer, end, sees) in [(1, 20, true), (0, 15, true), (0, 30, false)] {
        for open in [true, false] {
            let row = format!("thread {storer}, end {end}, open {open}");
            let [before, after] = if open { [PLUG_BIT, 0] } else { [0, PLUG_BIT] };
            let mut rt = runtime_with_context(before);
            set_due(&mut rt, 10);
            let store = Step::Store(end, IRQ_MASK, after);
            let first = if storer == 1 { store } else { Step::Idle(20) };
            let seen = register(&mut rt, 1, vec![first, Step::Idle(200)], None);
            // The decrementer stays positive.
            seen.borrow_mut().decrementer = u32::MAX >> 1;
            if storer == 0 {
                register(&mut rt, 0, vec![store, Step::Idle(200)], None);
            }
            run_to_event(&mut rt, 10);

            assert_eq!(rt.hypervisor().refusal(), None, "{row}");
            let delivered = !seen.borrow().raisers.is_empty();
            assert_eq!(delivered, if sees { !open } else { open }, "{row}");
        }
    }
}

#[test]
fn the_return_of_a_call_tests_the_mask_of_the_calls_tick() {
    // Facts: `lv1.interrupt.test_of_the_shadow_against_the_mask.1`.
    //
    // The call ends 5 ticks after it starts. Each row: the ticks of the step of
    // the store, the mask before and after it, and what raises the interrupt. A
    // store of the call's own tick comes first.
    for (cost, before, after, raisers) in [
        (20, PLUG_BIT, 0, &[ExternalRaiser::Return][..]),
        (20, 0, PLUG_BIT, &[]),
        (5, PLUG_BIT, 0, &[]),
        (5, 0, PLUG_BIT, &[ExternalRaiser::Return]),
    ] {
        let row = format!("cost {cost}, before {before:#x}");
        let mut rt = runtime(before);
        let mut script = setup();
        let send = [SEND_EVENT_LOCALLY, PORT, 0, 0, 0, 0, 0, 0, 0];
        script.push(Step::CallCosting(5, SEND_SC, send));
        let seen = register(&mut rt, 1, script, None);
        for _ in 0..setup().len() {
            step(&mut rt);
        }
        let store = Step::Store(cost, IRQ_MASK, after);
        // The step of the store starts at the same tick as the call, and runs
        // first.
        let store = spawn(&mut rt, 0, vec![store], None, KERNEL_MSR, 0).0;
        rt.set_scheduler(Prefers(store));
        assert_eq!(step(&mut rt), store);
        rt.set_scheduler(LowestClockScheduler::new());
        step(&mut rt);

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!(seen.borrow().raisers, raisers, "{row}");
    }
}

/// Selects one unit.
struct Prefers(UnitId);

impl Scheduler for Prefers {
    fn select_next(&mut self, _: &UnitRegistry) -> Option<UnitId> {
        Some(self.0)
    }
}

#[test]
fn an_event_reads_the_mask_that_an_earlier_transfer_wrote_under_a_later_store() {
    // The event comes at 10, and the store of the step that ends at 20 landed
    // before the transfer and the event. The transfer writes zeros before the
    // event, or at the event's tick, where the transfers come first.
    //
    // Each row: the tick of the transfer, the offset and the length of its
    // bytes in the mask doubleword, the value of the store, and whether thread 1
    // stays paused. The last transfer writes no bit of the plug, so the event
    // still reads that bit from before the store.
    const FROM: u64 = 0x1_A000;
    let rows = [
        (6, 0, 8, PLUG_BIT, true),
        (10, 0, 8, PLUG_BIT, true),
        (6, 4, 4, 0, false),
    ];
    for (transfer, offset, len, after, stays) in rows {
        let (mut rt, start) = paused();
        set_due(&mut rt, start + 10);
        let store = Step::Store(20, IRQ_MASK, after);
        let (issuer, _) = spawn(&mut rt, 0, vec![store], None, KERNEL_MSR, 0);
        register(&mut rt, BEHIND, vec![Step::Idle(1), Step::Idle(200)], None);
        let ends = [FROM, IRQ_MASK + offset]
            .map(|at| ByteRange::new(GuestAddr::new(at), len).expect("a range"));
        let clear = DmaRequest::new(DmaDirection::Put, ends[0], ends[1], issuer).expect("a put");
        let lands = GuestTicks::new(start + transfer);
        rt.dma_queue.enqueue(DmaCompletion::new(clear, lands), None);
        for _ in 0..STEP_CAP {
            if next_event(&rt) != Some(start + 10) {
                break;
            }
            step(&mut rt);
        }

        let event = next_event(&rt);
        assert_eq!(event, Some(start + 10 + PERIOD), "transfer at {transfer}");
        assert!(rt.dma_queue.is_empty(), "transfer at {transfer}");
        assert_eq!(is_paused(&rt), stays, "transfer at {transfer}");
    }
}

#[test]
fn only_the_written_bytes_of_the_boot_space_reach_a_kept_mask() {
    type Spans<'a> = &'a [(u64, u64)];
    const LOW: u64 = 0xFFFF_FFFF;
    // A doubleword past the four mask doublewords of the bitmap, which only the
    // history holds.
    const HELD: u64 = IRQ_MASK + 0x40;
    let mut rt = runtime_with_context(PLUG_BIT);
    for address in [IRQ_MASK, HELD] {
        rt.hypervisor.keep_mask_store(MaskStore {
            address,
            before: 0,
            tick: GuestTicks::new(20),
            written: u64::MAX,
            value: 0,
        });
    }
    // Each row: the address and the length of each store of a batch, and the
    // address and the written bits of each mask store that the batch gives.
    let rows: [(Spans, Spans); 9] = [
        (&[(IRQ_MASK - 8, 8)], &[]),
        (&[(IRQ_MASK - 4, 8)], &[(IRQ_MASK, !LOW)]),
        (&[(IRQ_MASK, 4)], &[(IRQ_MASK, !LOW)]),
        (&[(IRQ_MASK, 4), (IRQ_MASK, 4)], &[(IRQ_MASK, !LOW)]),
        (&[(IRQ_MASK + 4, 4)], &[(IRQ_MASK, LOW)]),
        (
            &[(IRQ_MASK, 2), (IRQ_MASK + 6, 2)],
            &[(IRQ_MASK, 0xFFFF_0000_0000_FFFF)],
        ),
        (
            &[(IRQ_MASK + 6, 4)],
            &[(IRQ_MASK, 0xFFFF), (IRQ_MASK + 8, 0xFFFF << 48)],
        ),
        (&[(IRQ_MASK + 32, 8)], &[]),
        (&[(HELD, 8)], &[(HELD, u64::MAX)]),
    ];
    let batch = |stores: Spans| -> Vec<Effect> {
        let effect = |&(at, len): &(u64, u64)| Effect::SharedWriteIntent {
            range: ByteRange::new(GuestAddr::new(at), len).expect("a range"),
            bytes: WritePayload::new(vec![0; usize::try_from(len).expect("a length")]),
            source: UnitId::new(0),
            source_time: GuestTicks::ZERO,
        };
        stores.iter().map(effect).collect()
    };
    for (stores, expected) in rows {
        let given = rt.mask_stores_of(AddressSpaceId::BOOT, &batch(stores));
        let given: Vec<_> = given.iter().map(|s| (s.address, s.written)).collect();
        assert_eq!(given, expected, "{stores:x?}");
    }

    let child = AddressSpaceId::new(1);
    let stores = batch(&[(IRQ_MASK, 8)]);
    assert_eq!(rt.mask_stores_of(child, &stores), []);
    let kept = rt.sync_state_hash();
    rt.keep_host_mask_write(child, doubleword(IRQ_MASK));
    assert_eq!(rt.sync_state_hash(), kept);
    rt.keep_host_mask_write(AddressSpaceId::BOOT, doubleword(IRQ_MASK));
    assert_ne!(rt.sync_state_hash(), kept);
}

#[test]
fn a_mediated_take_tests_the_mask_of_the_steps_start() {
    // lv1's handler skips the vector entry when the shadow and the mask share no
    // bit [OFW-4.93 lv1 a:0x1A84-0x1AD4]. The store that clears the mask ends at
    // 20. No event and no call comes between the store and the take.
    //
    // Each row: the rounds of a step of each thread before the take, and the
    // counts of resumes and of vector entries. The take starts at 5 or at 25.
    for (rounds, counts) in [(1, (0, 1)), (2, (1, 0))] {
        let mut rt = runtime(PLUG_BIT);
        let mut script = setup();
        script.push(call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT]));
        script.extend([Step::Idle(5), Step::Idle(20)]);
        let (taker, seen) = spawn(&mut rt, 1, script, None, EE_OFF_MSR, SEND_SC + 4);
        for _ in 0..=setup().len() {
            step(&mut rt);
        }
        // The thread keeps EE = 0 until the take.
        assert!(std::mem::take(&mut seen.borrow_mut().mediated));
        let script = vec![Step::Store(20, IRQ_MASK, 0), Step::Idle(200)];
        let (storer, _) = spawn(&mut rt, 0, script, None, KERNEL_MSR, 0);
        for _ in 0..rounds {
            assert_eq!([step(&mut rt), step(&mut rt)], [taker, storer]);
        }
        seen.borrow_mut().mediated = true;

        assert_eq!(step(&mut rt), taker);

        let seen = seen.borrow();
        assert_eq!(seen.mediated_takes, 1, "{rounds} rounds");
        let given = (seen.resumes, seen.vector_entries);
        assert_eq!(given, counts, "{rounds} rounds");
    }
}

#[test]
fn a_restore_gives_back_the_old_mask_and_the_run_repeats() {
    let (mut rt, start) = paused();
    set_due(&mut rt, start + 10);
    let store = Step::Store(20, IRQ_MASK, 0);
    let (storer, _) = spawn(&mut rt, 0, vec![store], None, KERNEL_MSR, 0);
    register(&mut rt, BEHIND, vec![Step::Idle(1), Step::Idle(200)], None);
    assert_eq!(step(&mut rt), storer);
    let kept = rt.sync_state_hash();
    let snapshot = rt.snapshot();
    let mut ends = Vec::new();
    for _ in 0..2 {
        assert!(!rt.holds_no_mask_store());
        assert_eq!(rt.sync_state_hash(), kept);
        run_to_event(&mut rt, start + 10);
        assert!(!is_paused(&rt));
        ends.push(rt.sync_state_hash());
        rt.restore_into(&snapshot);
        rt.set_scheduler(LowestClockScheduler::new());
    }
    assert_eq!(ends[0], ends[1]);
    // The state after the last restore still holds the old mask.
    rt.hypervisor.reach_masks(GuestTicks::new(start + 20));
    assert_ne!(rt.sync_state_hash(), kept);
}

/// Steps `rt` until the display event at `tick` fired.
///
/// # Panics
///
/// Panics when the event does not fire within the step cap.
fn run_to_event(rt: &mut Runtime, tick: u64) {
    for _ in 0..STEP_CAP {
        if next_event(rt) != Some(tick) {
            return;
        }
        step(rt);
    }
    panic!("no display event within {STEP_CAP} steps");
}
