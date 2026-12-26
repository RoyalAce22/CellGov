//! The DEC = 0 write of a mediated take, and of a send that wakes a
//! paused thread, on a unit whose decrementer is negative.

use std::rc::Rc;

use cellgov_ps3_abi::lv1::call::{PAUSE, SEND_EVENT_LOCALLY};

use super::resume::sent_then_masked;
use super::{
    call, hrfid_fields, register, run, runtime, setup, CompareResult, Step, AFTER_PAUSE, PLUG_BIT,
    PORT, SEND_SC,
};

#[test]
fn a_mediated_take_writes_dec_0_only_where_the_unit_s_decrementer_is_negative() {
    // lv1's handler writes DEC = 0 for a negative decrementer
    // [OFW-4.93 lv1 a:0x1B88-0x1BA0], and then makes its shadow test
    // [OFW-4.93 lv1 a:0x1A84-0x1AD4]. The take is the unit's fifth step, and
    // each step costs one tick.
    // Each row gives the mask at the take, the decrementer, the writes, and
    // the counts of resumes and vector entries.
    let cleared = vec![(0, 5)];
    let rows = [
        (0, 0x7FFF_FFFF, vec![], (1, 0)),
        (0, 0x8000_0000, cleared.clone(), (1, 0)),
        (PLUG_BIT, 0x7FFF_FFFF, vec![], (0, 1)),
        (PLUG_BIT, 0x8000_0000, cleared, (0, 1)),
    ];
    for (mask, decrementer, writes, moves) in rows {
        let row = format!("mask {mask:#x} decrementer {decrementer:#x}");
        let (mut rt, seen) = sent_then_masked(mask);
        seen.borrow_mut().decrementer = decrementer;
        run(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        let seen = seen.borrow();
        assert_eq!(seen.mediated_takes, 1, "{row}");
        assert_eq!(seen.decrementer_writes, writes, "{row}");
        assert_eq!((seen.resumes, seen.vector_entries), moves, "{row}");
    }
}

#[test]
fn a_send_that_wakes_a_mode_1_pause_gives_dec_0_and_cr0_gt_only_where_dec_is_negative() {
    // The decrementer ends no mode 1 pause. lv1's interrupt entry sets the
    // byte at +1830 for a negative decrementer
    // [OFW-4.93 lv1 a:0x2C632C-0x2C6374], and the `hrfid` return from the
    // pause then writes DEC = 0 [OFW-4.93 lv1 a:0x102C-0x1050]
    // [OFW-4.93 lv1 a:0x1094-0x109C]. The return's compare of the byte with
    // 0 leaves CR0 [OFW-4.93 lv1 a:0x104C].
    let rows = [
        (0, 0, CompareResult::Equal),
        (0x7FFF_FFFF, 0, CompareResult::Equal),
        (0x8000_0000, 1, CompareResult::Greater),
        (0xFFFF_FFFF, 1, CompareResult::Greater),
    ];
    for (decrementer, writes, cr0) in rows {
        let mut rt = runtime(PLUG_BIT);
        let mut script = setup();
        script.push(call(SEND_SC, PAUSE, &[1]));
        let thread_1 = register(&mut rt, 1, script, None);
        thread_1.borrow_mut().decrementer = decrementer;
        let send = vec![Step::AwaitPause, call(SEND_SC, SEND_EVENT_LOCALLY, &[PORT])];
        register(&mut rt, 0, send, Some(Rc::clone(&thread_1)));
        run(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "{decrementer:#x}");
        let seen = thread_1.borrow();
        assert_eq!(seen.interrupts, 1, "{decrementer:#x}");
        let values: Vec<u32> = seen.decrementer_writes.iter().map(|w| w.0).collect();
        assert_eq!(values, vec![0; writes], "{decrementer:#x}");
        assert_eq!(
            seen.compare_fields.get(AFTER_PAUSE),
            Some(&Some(hrfid_fields(cr0))),
            "{decrementer:#x}"
        );
    }
}
