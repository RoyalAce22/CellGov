use std::collections::BTreeMap;

use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;

use super::ctr_flow::{CtrFlow, CtrWrites};
use super::reach::Reach;
use super::tests::word;
use super::*;

/// The address of the routine. The `mtctr` at its first word copies a CTR
/// that the scan cannot prove.
const ROUTINE: u64 = 0x1000;

/// The address of the last word below 4 GiB, where 32-bit mode wraps to 0.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address, and the effective address arithmetic wraps from 2^32 - 1 to 0.
const LAST_LOW_WORD: u64 = 0xFFFF_FFFC;

fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// `bla` to [`ROUTINE`].
fn call() -> u32 {
    word(PpuInstruction::B {
        offset: i32::try_from(ROUTINE).expect("a low address"),
        aa: true,
        link: true,
    })
}

/// `bcl 20,31,$+4`.
fn bcl_next() -> u32 {
    word(PpuInstruction::Bc {
        bo: 0b10100,
        bi: 31,
        offset: 4,
        aa: false,
        link: true,
    })
}

/// The address of each `bcctr` that the CTR flow over `routine` and
/// `others` leaves with a CTR that the scan cannot prove. `routine` is the
/// segment at [`ROUTINE`], and the flow takes the `mtctr` at its first word
/// to copy such a CTR.
fn lost_bcctrs(routine: Vec<u32>, others: &[(u64, Vec<u32>)]) -> BTreeSet<u64> {
    let mut segments = vec![CodeSegment {
        vaddr: ROUTINE,
        words: routine,
    }];
    segments.extend(others.iter().map(|(vaddr, words)| CodeSegment {
        vaddr: *vaddr,
        words: words.clone(),
    }));
    let code = Code::new(segments);
    let constants = BTreeMap::new();
    let (lost, ranged) = (BTreeSet::from([(0, ROUTINE)]), BTreeSet::new());
    let reach = Reach::every(&code);
    let writes = CtrWrites {
        constants: &constants,
        lost: &lost,
        ranged: &ranged,
    };
    let mut flow = CtrFlow::new(&code, writes, &reach);
    flow.run();
    flow.bcctr_targets(&mut BTreeMap::new())
}

/// The routine copies a lost CTR into r5 and returns. The word after each
/// call copies r5 into CTR, and a `bcctr` follows it. One call is at
/// 0x2000, so its return point is the next word. The other call is at the
/// last word below 4 GiB, so in 32-bit mode its return point is the word
/// at 0.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, a branch with LK = 1 places its effective address into LR with the high-order 32 bits at 0.
/// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00, and `bcctr` branches to CTR 0:61 || 0b00.
#[test]
fn a_returned_copy_of_a_lost_ctr_reaches_the_word_after_each_call_also_at_the_wrap() {
    let routine = vec![
        word(PpuInstruction::Mtctr { rs: 3 }),
        word(PpuInstruction::Mfctr { rt: 5 }),
        PPC_BLR,
    ];
    let copy = word(PpuInstruction::Mtctr { rs: 5 });
    let others = [
        (0x2000, vec![call(), copy, bctr()]),
        (LAST_LOW_WORD, vec![call()]),
        (0, vec![copy, bctr()]),
    ];
    assert_eq!(lost_bcctrs(routine, &others), BTreeSet::from([0x2008, 4]));
}

/// The routine returns a lost CTR. Each `bcl 20,31,$+4` reaches the next
/// word on both of its paths, so it runs no routine, and a `bclr` of the
/// routine can return there through LR. One such `bcl` is at 0x3000, so its
/// next word follows it. The other is at the last word below 4 GiB, so in
/// 32-bit mode its next word is the word at 0.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, a branch with LK = 1 places its effective address into LR with the high-order 32 bits at 0.
/// [PPC-Book1 p:25 s:2.4] `bclr` branches to LR 0:61 || 0b00, and `bcctr` branches to CTR 0:61 || 0b00.
#[test]
fn a_returned_lost_ctr_reaches_the_word_after_each_bcl_to_the_next_word_also_at_the_wrap() {
    let routine = vec![word(PpuInstruction::Mtctr { rs: 3 }), PPC_BLR];
    let others = [
        (0x3000, vec![bcl_next(), bctr()]),
        (LAST_LOW_WORD, vec![bcl_next()]),
        (0, vec![bctr()]),
    ];
    assert_eq!(lost_bcctrs(routine, &others), BTreeSet::from([0x3004, 0]));
}
