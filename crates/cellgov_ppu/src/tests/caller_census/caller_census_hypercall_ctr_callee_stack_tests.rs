use super::hypercall_ctr_copy_tests::{call, copy_stub, mfctr, mtctr};
use super::hypercall_ctr_stack_copy_tests::{RESOLVED, UNRESOLVED};
use super::hypercall_ctr_virtual_tests::{bctr, build, sites, OUTSIDE};
use super::hypercall_entry_tests::{code, word};
use super::*;

/// `mr ra,rs`, as `or ra,rs,rs`.
fn mr(ra: u8, rs: u8) -> u32 {
    word(PpuInstruction::Or {
        ra,
        rs,
        rb: rs,
        rc: false,
    })
}

/// `std rs,imm(ra)`.
fn std(rs: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Std { rs, ra, imm })
}

/// `ld rt,imm(ra)`.
fn ld(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Ld { rt, ra, imm })
}

/// Only `callee` can leave a site unresolved. The stub's fifth word
/// is `bl`, and the callee entry is 0x1000 bytes past it.
fn after_a_called_routine(callee: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut between = vec![call()];
    between.extend(build(0x300C));
    between.push(mtctr(3));
    let routine = code(OUTSIDE + 4 * 4 + 0x1000, callee);
    sites(vec![copy_stub(&between), routine])
}

/// [PPC-Book1 p:82 s:3.3.13] `mfctr`, a form of `mfspr`, copies CTR into RT.
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
#[test]
fn a_copy_of_ctr_that_a_called_routine_stores_through_a_copy_of_r1_comes_back_only_from_that_slot()
{
    // No code pointer names the callee. One case loads a different stack
    // slot to check that the store through r31 marks only its own slot.
    type Row = (&'static str, u32, [(u64, Option<u16>); 2]);
    let rows: [Row; 2] = [
        ("the slot that the copy went to", ld(0, 1, 16), UNRESOLVED),
        ("another slot", ld(0, 1, 24), RESOLVED),
    ];
    for (name, load, expected) in rows {
        let callee = [
            call(),
            mfctr(0),
            mr(31, 1),
            std(0, 31, 16),
            load,
            mtctr(0),
            bctr(),
        ];
        assert_eq!(after_a_called_routine(&callee), expected, "{name}");
    }
}
