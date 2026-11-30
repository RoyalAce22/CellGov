use super::tests::{at, pointer, word};
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

/// `mtspr spr,rs`.
///
/// [PPC-Book3 p:19 s:3.4] `mtspr` is primary opcode 31 with extended opcode 467, RS in bits 6:10 and the SPR number in bits 11:20 with its halves swapped.
pub(super) fn mtspr(spr: u16, rs: u8) -> u32 {
    let spr = u32::from(spr);
    (31 << 26) | (u32::from(rs) << 21) | ((spr & 0x1F) << 16) | ((spr >> 5) << 11) | (467 << 1)
}

/// [PPC-Book3 p:119 s:Appendix G] `rfid` is an XL-form word with primary opcode 19 and extended opcode 18.
const RFID: u32 = (19 << 26) | (18 << 1);

fn li(rt: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra: 0, imm })
}

pub(super) fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

fn blr() -> u32 {
    word(PpuInstruction::Bclr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// A `b` or a `bl` to the word `words` words after it.
pub(super) fn b(words: i32, link: bool) -> u32 {
    word(PpuInstruction::B {
        offset: 4 * words,
        aa: false,
        link,
    })
}

/// Four words that leave in r3 a value for which the join of the loop
/// drops constants past any bound: `li r3,0x100`, then a loop of
/// `addi r3,r3,4; clrldi r3,r3,1` that `bne` closes. The `clrldi` makes
/// the step of the loop more than one constant add.
pub(super) fn lost_r3() -> [u32; 4] {
    [
        li(3, 0x100),
        word(PpuInstruction::Addi {
            rt: 3,
            ra: 3,
            imm: 4,
        }),
        word(PpuInstruction::Rldicl {
            ra: 3,
            rs: 3,
            sh: 0,
            mb: 1,
            rc: false,
        }),
        word(PpuInstruction::Bc {
            bo: 0b00100,
            bi: 2,
            offset: -8,
            aa: false,
            link: false,
        }),
    ]
}

/// The lost targets of an image whose only code segment is `words`, at
/// the address of word 0, which a code pointer names.
pub(super) fn lost_targets(words: &[u32]) -> BTreeSet<u64> {
    let code = Code::new(vec![CodeSegment {
        vaddr: at(0),
        words: words.to_vec(),
    }]);
    indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .lost_targets
}

/// The `bctr` takes the lost SRR0 to the stub, whose `rfid` then fetches
/// from it.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00 and alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_that_a_bctr_reaches_after_a_lost_srr0_write_is_lost() {
    let mut words = lost_r3().to_vec();
    let stub = at(9);
    words.extend([
        mtspr(SPR_SRR0, 3),
        word(PpuInstruction::Addis {
            rt: 5,
            ra: 0,
            imm: i16::try_from(stub >> 16).expect("a low address"),
        }),
        word(PpuInstruction::Ori {
            ra: 5,
            rs: 5,
            imm: u16::try_from(stub & 0xFFFF).expect("16 bits"),
        }),
        word(PpuInstruction::Mtctr { rs: 5 }),
        bctr(),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(10)]));
}

/// `mfspr rt,spr`.
///
/// [PPC-Book3 p:21 s:3.4] `mfspr` is primary opcode 31 with extended opcode 339, and it places the SPR that its SPR field names into RT.
pub(super) fn mfspr(rt: u8, spr: u16) -> u32 {
    let spr = u32::from(spr);
    (31 << 26) | (u32::from(rt) << 21) | ((spr & 0x1F) << 16) | ((spr >> 5) << 11) | (339 << 1)
}

/// The first `rfid` takes the lost SRR1 to the stub that its constant
/// SRR0 names. The stub copies SRR1 into SRR0, so its `rfid` fetches
/// from a lost SRR0.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` alters only MSR, and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_that_an_rfid_enters_with_a_lost_srr1_is_lost_after_a_copy_of_srr1_into_srr0() {
    let mut words = lost_r3().to_vec();
    let stub = at(9);
    words.extend([
        mtspr(SPR_SRR1, 3),
        word(PpuInstruction::Addis {
            rt: 5,
            ra: 0,
            imm: i16::try_from(stub >> 16).expect("a low address"),
        }),
        word(PpuInstruction::Ori {
            ra: 5,
            rs: 5,
            imm: u16::try_from(stub & 0xFFFF).expect("16 bits"),
        }),
        mtspr(SPR_SRR0, 5),
        RFID,
        mfspr(6, SPR_SRR1),
        mtspr(SPR_SRR0, 6),
        RFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(11)]));
}

/// The routine writes a lost SRR0 and returns, and the caller's `rfid`
/// fetches from it. The caller writes SRR0 from a constant before the
/// call, so SRR0 has no lost mark on the caller's path.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00 and alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_after_a_call_whose_routine_writes_a_lost_srr0_is_lost() {
    let mut words = vec![
        li(5, 0x40),
        mtspr(SPR_SRR0, 5),
        b(3, true),
        mtspr(SPR_SRR1, 4),
        RFID,
    ];
    words.extend(lost_r3());
    words.extend([mtspr(SPR_SRR0, 3), blr()]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(4)]));
}

/// The case above with the call at the last word of one code segment and
/// the `mtspr` to SRR1 at the first word of the next one. The routine
/// returns across the segment boundary.
///
/// [PPC-Book1 p:24 s:2.4] A branch with LK = 1 sets LR to CIA + 4.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_after_a_call_at_the_last_word_of_a_segment_whose_routine_writes_a_lost_srr0_is_lost() {
    let mut returned = vec![mtspr(SPR_SRR1, 4), RFID];
    returned.extend(lost_r3());
    returned.extend([mtspr(SPR_SRR0, 3), blr()]);
    let code = Code::new(vec![
        CodeSegment {
            vaddr: at(0),
            words: vec![li(5, 0x40), mtspr(SPR_SRR0, 5), b(3, true)],
        },
        CodeSegment {
            vaddr: at(3),
            words: returned,
        },
    ]);
    let lost = indirect_entries(&[], &[pointer()], &code)
        .expect("the code has no jump table")
        .lost_targets;
    assert_eq!(lost, BTreeSet::from([at(4)]));
}

/// The caller writes a lost SRR0 and calls a routine whose `rfid`
/// fetches from it.
///
/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0 under the new MSR.
#[test]
fn an_rfid_in_a_routine_that_a_call_reaches_after_a_lost_srr0_write_is_lost() {
    let mut words = lost_r3().to_vec();
    words.extend([
        mtspr(SPR_SRR0, 3),
        b(2, true),
        b(0, false),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    assert_eq!(lost_targets(&words), BTreeSet::from([at(8)]));
}

/// The address of the first of the [`PATHS`] four-word windows that the
/// `rfid` of [`carried_drop`] can enter at their second word.
const WINDOWS: u64 = 0x3000;

/// The number of paths that bring a different window address in r3 to
/// the join of [`carried_drop`]: one more than the join keeps before its
/// bound rises.
const PATHS: u64 = 17;

/// The bound of an image whose paths each load the address of one window
/// in r3 and branch to one join. The join adds 4 to r3, copies it to
/// SRR0, and a `bctr` takes it to a stub that runs `rfid` with MSR\[IR\]
/// in SRR1. A code pointer names the first word of each path.
fn carried_drop() -> IndirectBound {
    let join = 2 * PATHS;
    let mut words = Vec::new();
    for path in 0..PATHS {
        let window = WINDOWS + 16 * path;
        words.push(li(3, i16::try_from(window).expect("a low address")));
        let from = i32::try_from(2 * path + 1).expect("a short path list");
        words.push(b(
            i32::try_from(join).expect("a short path list") - from,
            false,
        ));
    }
    let stub = at(join + 6);
    words.extend([
        word(PpuInstruction::Addi {
            rt: 3,
            ra: 3,
            imm: 4,
        }),
        mtspr(SPR_SRR0, 3),
        word(PpuInstruction::Addis {
            rt: 5,
            ra: 0,
            imm: i16::try_from(stub >> 16).expect("a low address"),
        }),
        word(PpuInstruction::Ori {
            ra: 5,
            rs: 5,
            imm: u16::try_from(stub & 0xFFFF).expect("16 bits"),
        }),
        word(PpuInstruction::Mtctr { rs: 5 }),
        bctr(),
        li(4, i16::try_from(MSR_IR).expect("a low MSR bit")),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    let code = Code::new(vec![
        CodeSegment {
            vaddr: at(0),
            words,
        },
        CodeSegment {
            vaddr: WINDOWS,
            words: vec![PPC_NOP; usize::try_from(4 * PATHS).expect("a short list")],
        },
    ]);
    let starts: Vec<u8> = (0..PATHS)
        .flat_map(|path| at(2 * path).to_be_bytes())
        .collect();
    let files = [FileSegment {
        vaddr: 0x4_0000,
        bytes: &starts,
    }];
    indirect_entries(&[], &files, &code).expect("the code has no jump table")
}

/// The carried mark keeps the origin of its drop, so the bound of the
/// join rises. The join then keeps each window address, and its `addi`
/// names the second word of each window.
#[test]
fn a_lost_srr0_that_a_bctr_carries_raises_the_bound_of_its_drop() {
    let bound = carried_drop();
    assert_eq!(bound.lost_targets, BTreeSet::new());
    let named: Vec<u64> = (0..PATHS).map(|path| WINDOWS + 16 * path + 4).collect();
    assert_eq!(named.len(), 17);
    for address in named {
        assert!(bound.entries.contains(&address), "{address:#x}");
    }
}
