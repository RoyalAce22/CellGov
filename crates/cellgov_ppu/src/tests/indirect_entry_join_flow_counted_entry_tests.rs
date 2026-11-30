use std::collections::{BTreeMap, BTreeSet};

use super::super::tests::word;
use super::super::toc::FunctionWords;
use super::*;
use crate::hypercall_cfg::CodeSegment;

/// The address of the first word of the code.
const BASE: u64 = 0x1_0000;

/// The position of the head of the loop of [`loop_code`].
const HEAD: (usize, usize) = (0, 2);

/// The first constant of a full entry. The entry holds it and each
/// [`COUNTED_ENTRIES`] - 1 multiples of 4 above it.
const FIRST_ENTERED: u64 = 0x4_0000;

/// `li r9,4; mtctr r9; loop: addi r3,r3,4; bdnz loop`.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if the decremented CTR M:63 is not 0.
fn loop_code() -> Code {
    let words = vec![
        word(PpuInstruction::Addi {
            rt: 9,
            ra: 0,
            imm: 4,
        }),
        word(PpuInstruction::Mtctr { rs: 9 }),
        word(PpuInstruction::Addi {
            rt: 3,
            ra: 3,
            imm: 4,
        }),
        word(PpuInstruction::Bc {
            bo: 0b10000,
            bi: 0,
            offset: -4,
            aa: false,
            link: false,
        }),
    ];
    Code::new(vec![CodeSegment { vaddr: BASE, words }])
}

/// Runs a flow over [`loop_code`] and sets the entry of r3 at the head to
/// [`COUNTED_ENTRIES`] constants and the flag `more`. The flow then enters
/// the head with r3 at `constant`. Returns the queued head, if the flow
/// queues one, and the `more` flag of the entry after the entry.
fn enter_full_head_with(more: bool, constant: u64) -> (Option<(usize, usize)>, bool) {
    let code = loop_code();
    let functions = BTreeMap::new();
    let function_words = FunctionWords::new(&code, &functions);
    let every = Value::sorted(Vec::new());
    let join_words = JoinWords::new(&code);
    let reach = Reach::every(&code);
    let bounds = Bounds::default();
    let entries = EntryWords::default();
    let mut flow = JoinFlow::run(
        &join_words,
        &function_words.tocs,
        &every,
        &bounds,
        &reach,
        &entries,
        false,
    );
    let slot = join_words
        .joins
        .iter()
        .position(|&join| join == HEAD)
        .expect("the head is a join word");
    assert!(
        flow.counted(slot).is_some(),
        "the head starts a counted loop"
    );
    let full: BTreeSet<u64> = (0..COUNTED_ENTRIES as u64)
        .map(|index| FIRST_ENTERED + 4 * index)
        .collect();
    flow.entered.insert(
        (slot, 3),
        CountedEntry {
            constants: full,
            more,
        },
    );
    let mut constants = Constants::default();
    constants.gprs[3] = Some(Value::One(constant));
    let mut work = Worklist::new(&join_words.steps);
    flow.enter_counted(slot, &mut constants, &mut work);
    (work.pop(), flow.entered[&(slot, 3)].more)
}

#[test]
fn a_path_whose_constant_overflows_a_full_counted_entry_queues_the_head_again() {
    let past_full = FIRST_ENTERED + 4 * COUNTED_ENTRIES as u64;
    assert_eq!(enter_full_head_with(false, past_full), (Some(HEAD), true));
}

#[test]
fn a_path_whose_constant_a_full_counted_entry_holds_does_not_queue_the_head() {
    assert_eq!(enter_full_head_with(false, FIRST_ENTERED), (None, false));
}

/// An entry that already has more constants than it keeps admits each
/// constant at the `bdnz`, so one more constant changes nothing there.
#[test]
fn a_path_whose_constant_overflows_an_entry_that_already_overflowed_does_not_queue_the_head() {
    let past_full = FIRST_ENTERED + 4 * COUNTED_ENTRIES as u64;
    assert_eq!(enter_full_head_with(true, past_full), (None, true));
}
