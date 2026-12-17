use super::hypercall_ctr_decrement_tests::SC;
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
/// the slot with a constant first, keeps the site resolved.
///
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:43 s:3.3.3] `stdu` stores RS at EA and places EA into RA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:44 s:3.3.4] `lhbrx` and `lwbrx` load the bytes of the halfword or the word at EA in reverse order.
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
#[test]
fn a_copy_of_lr_reached_through_a_copy_of_r1_keeps_its_mark() {
    let ldbrx = word(PpuInstruction::Ldbrx {
        rt: 0,
        ra: 0,
        rb: 11,
    });
    let cases: [(&str, Vec<u32>, Option<u16>); 7] = [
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
    ];
    for (name, routine, ordinal) in cases {
        assert_eq!(ordinals_with_routine(&routine), [(SC, ordinal)], "{name}");
    }
}
