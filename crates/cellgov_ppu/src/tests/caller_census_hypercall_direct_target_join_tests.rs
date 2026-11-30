use super::hypercall_ctr_decrement_tests::bc;
use super::hypercall_entry_tests::Segment;
use super::hypercall_real_mode_switch_tests::{lis_sf, msr_stub, mtmsrd, ori, site, SC};
use super::hypercall_tests::NOP;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_IR;

/// A stub that builds an MSR value with SF and IR at 1 in r5, runs
/// `skip`, and then `nop`, `mtmsrd r5`, and a branch to the path past the
/// window's `blr`.
///
/// `skip` is the word at index 2, so a `bc` there to the byte offset 8
/// branches to the `mtmsrd`, which is not the word after the `bc`.
fn stub(skip: u32) -> Segment {
    msr_stub(&[lis_sf(5), ori(5, MSR_IR), skip, NOP], mtmsrd(5, false))
}

/// [PPC-Book1 p:24 s:2.4] `bc` reaches CIA + EXTS(displacement) when the condition holds, and else falls through.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
#[test]
fn a_word_that_a_conditional_branch_reaches_other_than_as_the_next_word_forgets_its_registers() {
    assert_eq!(site(76, stub(NOP)), [(SC, Some(75))]);
    assert_eq!(site(76, stub(bc(0b01100, 8))), [(SC, None)]);
}

/// [PPC-Book1 p:24 s:2.4] `bc` reaches CIA + EXTS(displacement) when the condition holds, and else falls through.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
#[test]
fn a_conditional_branch_to_the_next_word_leaves_the_registers_of_that_word_as_they_were() {
    let next = msr_stub(
        &[lis_sf(5), ori(5, MSR_IR), bc(0b01100, 4)],
        mtmsrd(5, false),
    );
    assert_eq!(site(76, next), [(SC, Some(75))]);
}
