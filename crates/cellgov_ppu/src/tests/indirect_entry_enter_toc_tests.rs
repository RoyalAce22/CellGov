use super::constants::{Constants, Value};
use super::lost::{Origins, Steps};
use super::toc::{FunctionToc, WordToc};

/// The TOC that a descriptor gives in these tests.
const TOC: u64 = 0x1000;

/// The bit of r2 in a GPR mask.
const R2: u32 = 1 << 2;

/// The constants with a lost r2 from one constant step of 8. r2 can also
/// hold a value for which the scan keeps no constant and no lost mark.
fn lost_r2_that_can_hold_an_unheld_value() -> Constants {
    let mut constants = Constants::default();
    constants
        .marks
        .lost_gprs
        .set(2, Some(Origins::unnamed().added(8, 0)));
    constants.marks.unheld = R2;
    constants
}

/// A word that only the paths with no word that writes r2 reach has the
/// TOC in r2, so r2 holds no value that the scan does not keep. The lost
/// mark of r2 then keeps its single step.
///
/// [OFW-4.93 lv2_kernel a:0x80000000002765e4-0x8000000000276600] A call through a descriptor loads LR from its first doubleword and r2 from its second.
#[test]
fn a_toc_that_no_word_writing_r2_precedes_makes_r2_hold_no_unkept_value() {
    let mut constants = lost_r2_that_can_hold_an_unheld_value();
    let toc = WordToc {
        toc: FunctionToc::Toc(TOC),
        written: false,
    };
    constants.enter_toc(toc, &Value::One(TOC));
    assert_eq!(constants.marks.unheld & R2, 0);
    assert_eq!(constants.lost(2).map(Origins::steps), Some(Steps::By(8)));
}

/// A word that a path with a word that writes r2 reaches can have a
/// value there that the scan does not keep, so the lost mark of r2 keeps
/// no single step.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR, so r2 at the target of a branch is r2 at the branch.
#[test]
fn a_toc_that_a_word_writing_r2_can_precede_leaves_r2_able_to_hold_an_unkept_value() {
    let mut constants = lost_r2_that_can_hold_an_unheld_value();
    let toc = WordToc {
        toc: FunctionToc::Toc(TOC),
        written: true,
    };
    constants.enter_toc(toc, &Value::One(TOC));
    assert_eq!(constants.marks.unheld & R2, R2);
    assert_eq!(constants.lost(2).map(Origins::steps), Some(Steps::Any));
}
