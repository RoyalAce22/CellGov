//! The census LR after an `sc` with LEV = 1 against the LR that the
//! reference console's lv1 left in the `lv1_sc_return_registers` capture.

use super::hypercall_lr_tests::{caller_lr, lr_constants, CALLER_LR, SC_AT};
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::lv1::table::HYPERCALL_TABLE_ENTRIES;

/// The size in bytes of one case in the capture's payload: the number,
/// the XER sent, an address, then r0, r3, r11, r12, CR, XER, LR and CTR.
const CASE_BYTES: usize = 88;

/// The mark that the probe puts in LR before case `case`.
fn sent_lr(case: usize) -> u64 {
    0xC0DE_0000_0000_0000 | 32 << 8 | case as u64
}

/// Each call's number and the LR it returned, in payload order.
/// It returns `None` when the probe has no capture under the reference profile.
fn console_lr_by_number() -> Option<Vec<(u64, u64)>> {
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
                (w(0), w(9))
            })
            .collect(),
    )
}

/// Every LR that the console's lv1 left after a user-mode `sc 1` is a
/// value the census holds after its `sc`: a call past the end of the
/// hypercall table leaves the caller's LR, and a call in the table leaves
/// an address of lv1.
///
/// The capture is at the 4.93 firmware, so it settles `HRFID_LR` and not
/// `HRFID_EARLY_LR`.
#[test]
fn the_census_lr_after_a_hypercall_holds_each_lr_the_console_left() {
    let mut path = caller_lr();
    path.step(SC_AT, PPC_SC_1);
    let held = lr_constants(&path);
    let mut kept = 0;
    let mut written = 0;
    let Some(console) = console_lr_by_number() else {
        return;
    };
    for (case, (number, lr)) in console.into_iter().enumerate() {
        if number >= HYPERCALL_TABLE_ENTRIES {
            assert_eq!(lr, sent_lr(case), "case {case}: past the table");
            assert!(
                held.values().any(|c| c == &vec![CALLER_LR]),
                "case {case}: the census keeps the caller's LR"
            );
            kept += 1;
        } else {
            assert!(
                held.get(&SC_AT).is_some_and(|c| c.contains(&lr)),
                "case {case}: the census holds the console's LR {lr:#x}"
            );
            written += 1;
        }
    }
    assert_eq!((kept, written), (6, 4));
}
