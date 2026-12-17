use super::hypercall_ctr_decrement_tests::SC;
use super::hypercall_ctr_memory_copy_tests::{lq, stq};
use super::hypercall_entry_tests::word;
use super::hypercall_skip_return_tests::{mflr, mtlr, ordinals_with_routine};
use super::hypercall_tests::li;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;

fn std(rs: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Std { rs, ra, imm })
}

fn ld(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Ld { rt, ra, imm })
}

fn addi(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra, imm })
}

fn mr(ra: u8, rs: u8) -> u32 {
    word(PpuInstruction::Or {
        ra,
        rs,
        rb: rs,
        rc: false,
    })
}

/// `stdu r1,-64(r1)`, which stores the back chain and moves r1 down by 64.
fn stdu_frame() -> u32 {
    word(PpuInstruction::Stdu {
        rs: 1,
        ra: 1,
        imm: -64,
    })
}

/// Each routine saves a copy of LR at 16 from r1, and reaches that slot
/// through another base than r1, or through an r1 that a copy of r1 wrote.
/// A routine that steps the copy it loads back leaves every site
/// unresolved. A routine that loads the copy unchanged, or that overwrote
/// the slot with a constant first, keeps the site resolved. A byte-reversed
/// store steps the copy. A conditional store can leave the slot as it was.
/// A divide or an `lswx` into r1 can leave r1 unchanged, so the slots keep
/// the stepped copy. An `lq` or an `stq` moves the copy as two doublewords.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:43 s:3.3.3] `stdu` stores RS at EA and places EA into RA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:44 s:3.3.4] `lhbrx` and `lwbrx` load the bytes of the halfword or the word at EA in reverse order.
/// [CBE-Handbook p:733 s:A.2] The PPE adds `ldbrx`, which loads the doubleword at EA into RT with its bytes in reverse order.
/// [CBE-Handbook p:734 s:A.2.1] The PPE adds `sdbrx`, which stores the doubleword of RS at EA with its bytes in reverse order.
/// [PPC-Book2 p:25 s:3.3] `stdcx.` stores only while a reservation holds, and otherwise leaves storage as it was.
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book3 p:92 s:8.4] `lq` loads the quadword at EA into RT and RT+1, and `stq` stores RS and RS+1 into the quadword at EA.
/// [PPC-Book1 p:58] For `divd`, a divisor of 0 or a quotient that overflows leaves the contents of RT undefined.
/// [PPC-Book1 p:48 s:3.3.6] `lswx` loads the number of bytes that XER\[57:63\] gives, and with a count of 0 the contents of RT are undefined.
#[test]
fn a_copy_of_lr_reached_through_a_copy_of_r1_keeps_its_mark() {
    let ldbrx = word(PpuInstruction::Ldbrx {
        rt: 0,
        ra: 0,
        rb: 11,
    });
    let sdbrx = word(PpuInstruction::Sdbrx {
        rs: 0,
        ra: 0,
        rb: 11,
    });
    let stdcx = word(PpuInstruction::Stdcx {
        rs: 10,
        ra: 0,
        rb: 11,
    });
    let divd_r1 = word(PpuInstruction::Divd {
        rt: 1,
        ra: 1,
        rb: 4,
        oe: false,
        rc: false,
    });
    let lswx = word(PpuInstruction::Lswx {
        rt: 1,
        ra: 0,
        rb: 4,
    });
    let cases: [(&str, Vec<u32>, Option<u16>); 13] = [
        (
            "a byte-reversed load of the copy through a copy of r1",
            vec![
                mflr(0),
                std(0, 1, 16),
                addi(11, 1, 16),
                ldbrx,
                mtlr(0),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a load of the copy that a byte-reversed store through a copy of r1 wrote",
            vec![
                mflr(0),
                addi(11, 1, 16),
                sdbrx,
                ld(0, 1, 16),
                mtlr(0),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped copy loaded across a divide that can leave r1 unchanged",
            vec![
                mflr(12),
                addi(12, 12, 8),
                std(12, 1, 16),
                divd_r1,
                ld(12, 1, 16),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped copy loaded across an lswx that can leave r1 unchanged",
            vec![
                mflr(12),
                addi(12, 12, 8),
                std(12, 1, 16),
                lswx,
                ld(12, 1, 16),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped copy loaded by an lq through a copy of r1",
            vec![
                mflr(12),
                addi(12, 12, 4),
                std(12, 1, 16),
                addi(11, 1, 16),
                lq(12, 11, 0),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped copy stored by an stq through a copy of r1",
            vec![
                mflr(12),
                addi(12, 12, 4),
                addi(11, 1, 16),
                stq(12, 11, 0),
                ld(12, 1, 16),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped load after a load of the back chain into r1",
            vec![
                mflr(12),
                std(12, 1, 16),
                stdu_frame(),
                ld(1, 1, 0),
                ld(12, 1, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped load after a move of the back chain into r1",
            vec![
                mflr(12),
                std(12, 1, 16),
                stdu_frame(),
                ld(11, 1, 0),
                mr(1, 11),
                ld(12, 1, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped load of a copy stored through a copy of r1",
            vec![
                mflr(12),
                addi(11, 1, 16),
                std(12, 11, 0),
                ld(12, 1, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped load of a slot that a conditional store through a copy of r1 can leave",
            vec![
                mflr(12),
                std(12, 1, 16),
                addi(11, 1, 16),
                li(10, 0),
                stdcx,
                ld(12, 1, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "a stepped load of a slot that a constant overwrote through a copy of r1",
            vec![
                mflr(12),
                std(12, 1, 16),
                addi(11, 1, 16),
                li(10, 0),
                std(10, 11, 0),
                ld(12, 1, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            Some(75),
        ),
        (
            "a stepped load of the copy through the back chain",
            vec![
                mflr(12),
                std(12, 1, 16),
                stdu_frame(),
                ld(11, 1, 0),
                ld(12, 11, 16),
                addi(12, 12, 4),
                mtlr(12),
                PPC_BLR,
            ],
            None,
        ),
        (
            "an unstepped load of the copy through the back chain",
            vec![
                mflr(0),
                std(0, 1, 16),
                stdu_frame(),
                ld(11, 1, 0),
                ld(0, 11, 16),
                mtlr(0),
                mr(1, 11),
                PPC_BLR,
            ],
            Some(75),
        ),
    ];
    let mut bad = Vec::new();
    for (name, routine, ordinal) in cases {
        if ordinals_with_routine(&routine) != [(SC, ordinal)] {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
