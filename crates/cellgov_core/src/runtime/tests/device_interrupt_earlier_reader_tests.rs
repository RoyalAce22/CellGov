//! A hypercall or a sample at an earlier tick than a kept change reads the
//! device line of its own tick.

use cellgov_ps3_abi::lv1::call::END_OF_INTERRUPT_EXT;

use super::*;

/// A store of this word makes the line unknown.
const LOSE: u32 = 2;

/// The rule of a test register file: the word takes each store but [`LOSE`].
fn store_or_lose(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView,
) -> bool {
    if store.value == LOSE {
        lose_word(words, index, store, dma)
    } else {
        store_word(words, index, store, dma)
    }
}

/// A runtime whose one routed line has the state of `word`. No outlet is bound
/// to the line.
fn runtime_with_unbound_line(word: RegisterWord) -> Runtime {
    let mut rt = runtime_with(&[]);
    rt.memory
        .declare_registers_with_line(&[(DEVICE, word)], 0, store_or_lose, None, bit_0)
        .expect("the register file");
    rt.route_register_line(DEVICE, INTERRUPT);
    rt
}

/// A runtime of [`runtime_with_unbound_line`] whose line has an outlet on
/// [`THREAD_1_PLUG`]. The outlet holds an event.
fn runtime_with_pending_outlet(word: RegisterWord) -> Runtime {
    let mut rt = runtime_with_unbound_line(word);
    bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
    let event = InterruptChange::EventPending(OUTLET);
    rt.hypervisor.apply_change_unchecked(event.into());
    rt
}

/// A step of the given cost that ends the interrupt on [`THREAD_1_PLUG`].
fn end_of_interrupt(cost: u64) -> Step {
    let ppe_id = game_os_logical_ppe_id("4.93").expect("the 4.93 logical PPE id");
    let plug = u64::from(THREAD_1_PLUG);
    let end = [END_OF_INTERRUPT_EXT, ppe_id, 1, plug, 0, 0, 0, 0, 0];
    Step::CallCosting(cost, SEND_SC, end)
}

#[test]
fn an_end_of_interrupt_before_two_kept_changes_reads_the_line_from_before_both() {
    // The line is low. One step raises it at the tick of the row, and its commit
    // comes first. The commit of another step then makes the line unknown at 20.
    // The end of interrupt is at 15.
    for raised in [20, 30] {
        let mut rt = runtime_with_pending_outlet(LOW);
        let script = vec![Step::Idle(5), end_of_interrupt(10), Step::Idle(50)];
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let script = vec![Step::Idle(1), Step::Idle(19)];
        let (loser, _) = spawn(&mut rt, 0, script, None, KERNEL_MSR, 0);
        let (raiser, _) = spawn(&mut rt, 3, vec![Step::Idle(raised)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind, "raised {raised}");
        assert_eq!(step(&mut rt), loser, "raised {raised}");
        step_with_store(&mut rt, raiser, 1);
        step_with_store(&mut rt, loser, LOSE);

        assert_eq!(step(&mut rt), behind, "raised {raised}");
        assert_eq!(rt.time(), GuestTicks::new(15), "raised {raised}");
        assert_eq!(rt.hypervisor().refusal(), None, "raised {raised}");
        assert!(!pending(&rt, OUTLET), "raised {raised}");
    }
}

#[test]
fn an_end_of_interrupt_before_a_kept_rise_reads_the_line_of_its_own_tick() {
    // One step ends at 20 and stores to the device. A thread behind it ends the
    // interrupt at 15. Each row gives the line at the start, the word that the
    // step stores, the word that the thread stores at 5, whether the outlet
    // holds an event after the call, and the refusal of the event at 20.
    // Facts: `topic:lv1.interrupt.a_device_interrupt_s_node`.
    let rows = [
        (LOW, 1, None, false, None),
        (LOW, LOSE, None, false, Some(LINE_REFUSED)),
        (HIGH, LOSE, None, true, None),
        (HIGH, LOSE, Some(0), false, Some(LINE_REFUSED)),
        (LOW, 1, Some(0), false, None),
    ];
    for (word, stored, earlier, again, refused) in rows {
        let row = format!("{word:?}, {stored} at 20, {earlier:?} at 5");
        let mut rt = runtime_with_pending_outlet(word);
        let script = vec![
            Step::Idle(1),
            Step::Idle(4),
            end_of_interrupt(10),
            Step::Idle(50),
            Step::Idle(50),
        ];
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let (other, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind, "{row}");
        step_with_store(&mut rt, other, stored);
        match earlier {
            Some(word) => step_with_store(&mut rt, behind, word),
            None => assert_eq!(step(&mut rt), behind, "{row}"),
        }

        assert_eq!(step(&mut rt), behind, "{row}");
        assert_eq!(rt.time(), GuestTicks::new(15), "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!(pending(&rt, OUTLET), again, "{row}");

        while rt.held_inputs.next_tick().is_some() {
            assert_eq!(step(&mut rt), behind, "{row}");
        }
        assert_eq!(rt.hypervisor().refusal(), refused, "{row}");
        assert_eq!(pending(&rt, OUTLET), refused.is_none(), "{row}");
    }
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "two register files share device interrupt 16")]
fn a_rise_of_a_line_that_two_register_files_share_is_a_broken_invariant() {
    let mut rt = runtime_with_low_line(None);
    rt.memory
        .declare_registers_with_line(&[(DEVICE + 4, LOW)], 0, store_word, None, bit_0)
        .expect("the register file");
    rt.route_register_line(DEVICE + 4, INTERRUPT);
    let (raiser, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
    step_with_store(&mut rt, raiser, 1);
}

#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "hypercall 12 changed a device line")]
fn a_hypercall_that_changes_a_device_line_is_a_broken_invariant() {
    let mut rt = runtime_with_line_that_a_write_raises();
    spawn(&mut rt, 1, setup().split_off(1), None, KERNEL_MSR, 0);
    run(&mut rt);
}

#[test]
fn an_outlet_bound_before_a_kept_change_gets_the_event_of_the_line_at_its_own_tick() {
    // One step ends at 20 and stores to the device, and the runtime keeps the
    // change. The outlet gets its binding between the steps of a lagging thread
    // that end at 12 and at 14. Each row gives the line at the start, the word
    // that the step stores, the words that the thread stores at 9 and at 12, and
    // whether the outlet holds an event at 14.
    let rows = [
        (LOW, 1, [Some(0), Some(0)], false),
        (LOW, 1, [Some(0), Some(1)], true),
        (HIGH, LOSE, [None, None], true),
    ];
    for (word, stored, earlier, at_binding) in rows {
        let row = format!("{word:?}, {stored} at 20, {earlier:?} at 9 and 12");
        let mut rt = runtime_with_unbound_line(word);
        let script = [1, 8, 3, 2, 50, 50].map(Step::Idle).to_vec();
        let (behind, _) = spawn(&mut rt, 1, script, None, KERNEL_MSR, 0);
        let (other, _) = spawn(&mut rt, 0, vec![Step::Idle(20)], None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), behind, "{row}");
        step_with_store(&mut rt, other, stored);
        for word in earlier {
            match word {
                Some(word) => step_with_store(&mut rt, behind, word),
                None => assert_eq!(step(&mut rt), behind, "{row}"),
            }
        }
        bind(&mut rt, INTERRUPT, OUTLET, THREAD_1_PLUG);
        assert!(!pending(&rt, OUTLET), "{row}");

        assert_eq!(step(&mut rt), behind, "{row}");
        assert_eq!(rt.time(), GuestTicks::new(14), "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert_eq!(pending(&rt, OUTLET), at_binding, "{row}");

        while rt.held_inputs.next_tick().is_some() {
            assert_eq!(step(&mut rt), behind, "{row}");
        }
        assert!(pending(&rt, OUTLET), "{row}");
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
    }
}
