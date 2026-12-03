//! The census CTR after an `sc` with LEV = 1 against the CTR that the
//! reference console's lv1 left in the `lv1_sc_return_registers` capture.

use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_SC_1};
use cellgov_ps3_abi::lv1::table::HYPERCALL_TABLE_ENTRIES;

use super::*;
use crate::instruction::encode::encode;

const BASE: u64 = 0x8000_0000_0010_0000;

/// The constant that the caller's `mtctr` writes.
const CALLER_CTR: u64 = 0x40;

/// The size in bytes of one case in the capture's payload: the number,
/// the XER sent, an address, then r0, r3, r11, r12, CR, XER, LR and CTR.
const CASE_BYTES: usize = 88;

/// The mark that the probe puts in CTR before case `case`.
fn sent_ctr(case: usize) -> u64 {
    0xC0DE_0000_0000_0000 | 33 << 8 | case as u64
}

/// Each call's number and the CTR it returned, in payload order.
/// It returns `None` when the probe has no capture under the reference profile.
fn console_ctr_by_number() -> Option<Vec<(u64, u64)>> {
    let path =
        cellgov_micro_suite::reference_capture!("lv1_sc_return_registers", "cgov_frame.bin")?;
    let frame = std::fs::read(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    assert_eq!(&frame[0..4], b"CGOV", "frame magic");
    let payload = &frame[8..];
    let word = |at: usize| u64::from_be_bytes(payload[at..at + 8].try_into().expect("8 bytes"));
    let count = word(0) as usize;
    assert_eq!(count, 10, "case count");
    assert_eq!(payload.len(), 8 + count * CASE_BYTES);
    Some(
        (0..count)
            .map(|case| {
                let w = |i: usize| word(8 + case * CASE_BYTES + 8 * i);
                (w(0), w(10))
            })
            .collect(),
    )
}

/// The CTR that the flow brings to the word after a `mtctr` of
/// [`CALLER_CTR`] and an `sc` with LEV = 1.
fn ctr_after_hypercall() -> Ctr {
    let mtctr = encode(&PpuInstruction::Mtctr { rs: 3 }).expect("the instruction encodes");
    let words = vec![mtctr, PPC_SC_1, PPC_BLR];
    let code = Code::new(vec![CodeSegment { vaddr: BASE, words }]);
    let constants = BTreeMap::from([((0, BASE), Value::One(CALLER_CTR))]);
    let (lost, ranged) = (BTreeSet::new(), BTreeSet::new());
    let reach = Reach::every(&code);
    let writes = CtrWrites {
        constants: &constants,
        lost: &lost,
        ranged: &ranged,
    };
    let mut flow = CtrFlow::new(&code, writes, &reach);
    flow.run();
    flow.at[0][2].ctr.clone()
}

/// Every CTR that the console's lv1 left after a user-mode `sc 1` is a
/// value the census holds after its `sc`: a call past the end of the
/// hypercall table leaves the caller's CTR, and a call in the table leaves
/// a CTR that is not the caller's, which the census holds as a value it
/// cannot prove.
///
/// [OFW-4.93 lv1 a:0x0F80] `mtctr r1` puts the table entry in CTR before the handler runs.
#[test]
fn the_census_ctr_after_a_hypercall_holds_each_ctr_the_console_left() {
    let after = ctr_after_hypercall();
    let kept_caller = after
        .known
        .values()
        .any(|value| value.constants() == [CALLER_CTR]);
    let mut kept = 0;
    let mut written = Vec::new();
    let Some(console) = console_ctr_by_number() else {
        return;
    };
    for (case, (number, ctr)) in console.into_iter().enumerate() {
        if number >= HYPERCALL_TABLE_ENTRIES {
            assert_eq!(ctr, sent_ctr(case), "case {case}: past the table");
            assert!(
                kept_caller,
                "case {case}: the census keeps the caller's CTR"
            );
            kept += 1;
        } else {
            assert_ne!(ctr, sent_ctr(case), "case {case}: in the table");
            assert!(
                after.lost,
                "case {case}: the census holds a CTR it cannot prove"
            );
            written.push(ctr);
        }
    }
    written.sort_unstable();
    written.dedup();
    assert_eq!(kept, 6);
    assert_eq!(written, [0x2C8B80, 0x2EBD38]);
}
