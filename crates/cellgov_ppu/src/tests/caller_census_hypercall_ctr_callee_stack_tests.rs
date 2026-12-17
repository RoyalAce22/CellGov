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

/// The sites when a stub calls a routine that `callee` gives and then
/// builds its own CTR, so the stub's `bctr` resolves and only `callee`
/// can leave a site unresolved.
///
/// The `bl` of [`call`] is the stub's fifth word, so its routine starts
/// 0x1000 bytes after it.
fn after_a_called_routine(callee: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut between = vec![call()];
    between.extend(build(0x300C));
    between.push(mtctr(3));
    let routine = code(OUTSIDE + 4 * 4 + 0x1000, callee);
    sites(vec![copy_stub(&between), routine])
}

/// A routine that a `bl` reaches, and that no code pointer names, copies
/// the CTR that a call of its own leaves into r0, and stores it through a
/// copy of r1 in r31. The routine loads the slot back through r1, or
/// loads another slot, and branches to CTR.
///
/// [PPC-Book1 p:82 s:3.3.13] `mfctr`, a form of `mfspr`, copies CTR into RT.
/// [PPC-Book1 p:43 s:3.3.3] `std` stores RS into the doubleword at EA.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
#[test]
fn a_copy_of_ctr_that_a_called_routine_stores_through_a_copy_of_r1_comes_back_only_from_that_slot()
{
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
