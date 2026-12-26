//! The DEC = 0 write of a mediated take on a unit whose decrementer is
//! negative.

use super::resume::sent_then_masked;
use super::{run, PLUG_BIT};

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
