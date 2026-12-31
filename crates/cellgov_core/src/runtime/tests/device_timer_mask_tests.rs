//! The interrupt mask that lv1 reads at the end of a device's action.

use super::*;

/// The number of the thread that has no plug and stays behind.
const BEHIND: u8 = 2;

#[test]
fn the_end_of_an_action_tests_the_mask_of_its_own_tick() {
    // Facts: `lv1.interrupt.raise_function.4`, `lv1.interrupt.raise_function.5`.
    //
    // Each row: the tick at which the step of the store ends, whether the mask
    // lets the end through before the store, and whether the end wakes thread 1.
    // The store changes the bit of the plug. A store of the end's own tick
    // comes first, as for a display event.
    let rows = [
        (END, true, false),
        (END, false, true),
        (END + 1, true, true),
        (END + 1, false, false),
    ];
    for (stored_at, open, wakes) in rows {
        let row = format!("stored at {stored_at}, open {open}");
        let [before, after] = if open { [PLUG_BIT, 0] } else { [0, PLUG_BIT] };
        let mut rt = runtime_with_action(end);
        let mask = ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8);
        let landed = (rt.memory).apply_commit(mask.expect("a range"), &before.to_be_bytes());
        landed.expect("the mask");
        // A pause in mode 1 leaves the wake to the interrupt.
        let pause = vec![call(SEND_SC, PAUSE, &[1]), Step::Idle(END * 9)];
        register(&mut rt, 1, pause, None);
        step(&mut rt);
        let cost = stored_at - rt.time().raw();
        let store = vec![Step::Store(cost, BITMAP + IRQ_MASK_OFFSET, after)];
        let (storer, _) = spawn(&mut rt, 0, store, None, KERNEL_MSR, 0);
        let idle = vec![Step::Idle(END * 9)];
        let (behind, _) = spawn(&mut rt, BEHIND, idle, None, KERNEL_MSR, 0);
        assert_eq!(step(&mut rt), storer, "{row}");
        assert!(!pending(&rt, OUTLET), "{row}: the end waits");
        assert_eq!(step(&mut rt), behind, "{row}");

        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        assert!(pending(&rt, OUTLET), "{row}");
        let interrupt = rt.hypervisor().groups().interrupt();
        let paused = interrupt.paused().thread(1).is_some();
        assert_eq!(paused, !wakes, "{row}");
    }
}
