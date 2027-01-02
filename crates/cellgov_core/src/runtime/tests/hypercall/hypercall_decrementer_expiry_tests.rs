//! A plug wake of a thread that a mode 1 `pause` holds, before and after
//! its decrementer expires.

use std::rc::Rc;

use cellgov_ps3_abi::lv1::call::{PAUSE, SEND_EVENT_LOCALLY};
use cellgov_time::TICKS_PER_TB_TICK;

use super::{
    call, hrfid_fields, register, run, runtime, setup, CompareResult, Step, AFTER_PAUSE, PLUG_BIT,
    PORT, SEND_SC,
};

/// The time base ticks from the start of the run to the decrementer's 0.
const DEC: u32 = 0x100;

#[test]
fn a_plug_wake_clears_dec_from_the_decrementer_s_expiry_on_whatever_dec_reads() {
    // lv1 takes the decrementer interrupt in the pause and sets a byte
    // [OFW-4.93 lv1 a:0x2C632C-0x2C637C]. The return of the thread writes
    // DEC = 0 for that byte [OFW-4.93 lv1 a:0x102C-0x1050]
    // [OFW-4.93 lv1 a:0x1094-0x109C]. The 32-bit decrementer reads positive
    // again 2^31 ticks after it expires.
    let dec = u64::from(DEC);
    // The time base ticks that the send costs, and whether the wake then
    // follows the expiry.
    let rows = [
        (dec / 2, false),
        (dec * 2, true),
        ((1 << 31) + dec * 2, true),
    ];
    for (cost, expired) in rows {
        let mut rt = runtime(PLUG_BIT);
        let mut script = setup();
        script.push(call(SEND_SC, PAUSE, &[1]));
        let thread_1 = register(&mut rt, 1, script, None);
        thread_1.borrow_mut().decrementer = DEC;
        let mut send_args = [0; 9];
        send_args[0] = SEND_EVENT_LOCALLY;
        send_args[1] = PORT;
        let send = Step::CallCosting(cost * TICKS_PER_TB_TICK, SEND_SC, send_args);
        let script = vec![Step::AwaitPause, send];
        register(&mut rt, 0, script, Some(Rc::clone(&thread_1)));
        run(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "cost {cost:#x}");
        let thread_1 = thread_1.borrow();
        assert_eq!(thread_1.interrupts, 1, "cost {cost:#x}");
        let writes: Vec<u32> = thread_1.decrementer_writes.iter().map(|w| w.0).collect();
        let (expected, cr0) = if expired {
            (vec![0], CompareResult::Greater)
        } else {
            (vec![], CompareResult::Equal)
        };
        assert_eq!(writes, expected, "cost {cost:#x}");
        assert_eq!(
            thread_1.compare_fields.get(AFTER_PAUSE),
            Some(&Some(hrfid_fields(cr0))),
            "cost {cost:#x}"
        );
    }
}
