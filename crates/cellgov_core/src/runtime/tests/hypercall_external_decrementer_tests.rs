//! The DEC = 0 write of a mediated take, and of the return of a call to
//! its caller, on a unit whose decrementer is negative.

use cellgov_ps3_abi::lv1::call::{GET_LOGICAL_PPE_ID, PAUSE};

use super::resume::sent_then_masked;
use super::{
    call, hrfid_fields, register, run, runtime, CompareResult, Step, KERNEL_MSR, PLUG_BIT, SEND_SC,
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
fn a_call_writes_dec_0_and_gives_cr0_gt_only_where_the_caller_s_dec_is_negative() {
    // The handler takes the caller's decrementer interrupt, whose entry sets
    // the byte at +1830 [OFW-4.93 lv1 a:0x2C632C-0x2C6374]. The `hrfid`
    // return then writes DEC = 0 [OFW-4.93 lv1 a:0x102C-0x1050]
    // [OFW-4.93 lv1 a:0x1094-0x109C], and its compare of the byte with 0
    // leaves CR0 [OFW-4.93 lv1 a:0x104C]. The return keeps the `sc`'s SRR0
    // and SRR1 in r11 and r12 [OFW-4.93 lv1 a:0x1038-0x103C]. A mode 0 pause
    // then ends at once [OFW-4.93 lv1 a:0x2C6924-0x2C692C]. A mode other than
    // 0 and 1 gets a failure in r3 and does not pause
    // [OFW-4.93 lv1 a:0x2EB784-0x2EB794]. The call's step costs one tick.
    // Each row gives the call, the decrementer, the writes and CR0.
    let ppe_id = call(SEND_SC, GET_LOGICAL_PPE_ID, &[]);
    let pause = |mode| call(SEND_SC, PAUSE, &[mode]);
    let rows: [(&str, Step, u32, usize, CompareResult); 5] = [
        ("ppe id", ppe_id, 0x7FFF_FFFF, 0, CompareResult::Equal),
        ("ppe id", ppe_id, 0x8000_0000, 1, CompareResult::Greater),
        ("mode 0", pause(0), 0x8000_0000, 1, CompareResult::Greater),
        ("mode 2", pause(2), 0x7FFF_FFFF, 0, CompareResult::Equal),
        ("mode 2", pause(2), 0xFFFF_FFFF, 1, CompareResult::Greater),
    ];
    for (name, step, decrementer, writes, cr0) in rows {
        let row = format!("{name} decrementer {decrementer:#x}");
        let mut rt = runtime(PLUG_BIT);
        let seen = register(&mut rt, 1, vec![step], None);
        seen.borrow_mut().decrementer = decrementer;
        run(&mut rt);
        assert_eq!(rt.hypervisor().refusal(), None, "{row}");
        let paused = rt.hypervisor().groups().interrupt().paused();
        assert_eq!(paused.threads().count(), 0, "{row}");
        let seen = seen.borrow();
        assert_eq!(seen.decrementer_writes, vec![(0, 1); writes], "{row}");
        let fields = Some(hrfid_fields(cr0));
        assert_eq!(seen.compare_fields.get(1), Some(&fields), "{row}");
        let returned = &seen.writes[1];
        assert_eq!(
            &returned[returned.len() - 2..],
            &[(11, 0), (12, KERNEL_MSR)],
            "{row}"
        );
    }
}
