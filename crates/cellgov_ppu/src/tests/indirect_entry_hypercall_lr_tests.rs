use std::collections::BTreeMap;

use super::constants::Constants;
use cellgov_ps3_abi::hw::ppc_isa::PPC_SC_1;
use cellgov_ps3_abi::lv1::dispatch::{HRFID_EARLY_LR, HRFID_LR};

/// [PPC-Book1 p:26 s:2.4.2 System Call Instruction] sc SC-form: OPCD 17, LEV at instruction bits 20:26, bit 30 set.
const SC_0: u32 = 0x4400_0002;

/// The LR value that the caller puts in LR before the `sc`.
pub(super) const CALLER_LR: u64 = 0x40;

/// The address of the `sc` in each path.
pub(super) const SC_AT: u64 = 8;

/// `li r5,CALLER_LR; mtlr r5`, at addresses 0 and 4.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` and `addis` add EXTS(SI) or EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:81 s:3.3.13] `mtspr` names LR with SPR 8.
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
pub(super) fn caller_lr() -> Constants {
    let mut path = Constants::default();
    path.step(0, (14 << 26) | (5 << 21) | CALLER_LR as u32);
    path.step(4, (31 << 26) | (5 << 21) | (8 << 16) | (467 << 1));
    path
}

/// The constants of each LR value in `constants`, by the word that
/// wrote it.
pub(super) fn lr_constants(constants: &Constants) -> BTreeMap<u64, Vec<u64>> {
    constants
        .lr
        .iter()
        .map(|(&by, value)| (by, value.constants().to_vec()))
        .collect()
}

/// After an `sc` with LEV = 1, LR keeps the caller's value and gains
/// both of lv1's LRs, keyed by the `sc`.
///
/// [OFW-4.93 lv1 a:0x1050] The return's last `bnel` writes LR = 0x1054.
/// [OFW-1.94 lv1 a:0x0A98] The return's last `bnel` writes LR = 0x0A9C.
#[test]
fn a_hypercall_keeps_the_callers_lr_and_adds_lv1s_lrs() {
    let mut path = caller_lr();
    path.step(SC_AT, PPC_SC_1);
    assert_eq!(
        lr_constants(&path),
        BTreeMap::from([
            (4, vec![CALLER_LR]),
            (SC_AT, vec![HRFID_EARLY_LR, HRFID_LR]),
        ])
    );
    assert!(!path.marks.lr_unknown);
    assert!(!path.lr_is_unheld());
}

/// An LR with no constant before the `sc` is unknown after it, with
/// both of lv1's LRs.
#[test]
fn a_hypercall_with_no_lr_constant_leaves_an_unknown_lr() {
    let mut path = Constants::default();
    path.step(SC_AT, PPC_SC_1);
    assert_eq!(
        lr_constants(&path),
        BTreeMap::from([(SC_AT, vec![HRFID_EARLY_LR, HRFID_LR])])
    );
    assert!(path.marks.lr_unknown);
}

/// An `sc` with LEV = 0 calls the kernel, so LR keeps only the caller's
/// value.
#[test]
fn a_system_call_keeps_only_the_callers_lr() {
    let mut path = caller_lr();
    path.step(SC_AT, SC_0);
    assert_eq!(lr_constants(&path), BTreeMap::from([(4, vec![CALLER_LR])]));
    assert!(!path.marks.lr_unknown);
}
