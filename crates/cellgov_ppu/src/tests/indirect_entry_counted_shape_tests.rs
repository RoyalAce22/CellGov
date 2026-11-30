use super::counted::{CountedAdd, CountedLoop};
use super::lost::{LostGprs, Origins, Steps};
use super::tests::word;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_NOP;

/// The address of the first word of each test's code.
const BASE: u64 = 0x1_0000;

/// The index of the head of [`looped`]'s loop.
const HEAD: usize = 2;

fn addi(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra, imm })
}

fn addis(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addis { rt, ra, imm })
}

fn mtctr(rs: u8) -> u32 {
    word(PpuInstruction::Mtctr { rs })
}

/// `bdnz` back `back` bytes.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if the decremented CTR M:63 is not 0.
fn bdnz(back: usize) -> u32 {
    let back = i16::try_from(back).expect("a short loop");
    word(PpuInstruction::Bc {
        bo: 0b10000,
        bi: 0,
        offset: -back,
        aa: false,
        link: false,
    })
}

/// `li r9,4; mtctr r9`, then `body` from [`HEAD`], then a `bdnz` to the
/// head.
fn looped(body: &[u32]) -> Vec<u32> {
    let mut words = vec![addi(9, 0, 4), mtctr(9)];
    words.extend(body);
    words.push(bdnz(4 * body.len()));
    words
}

/// The counted loop at [`HEAD`] of `words`, where only a fall-through
/// enters each word.
fn counted(words: &[u32]) -> Option<CountedLoop> {
    CountedLoop::at(words, BASE, HEAD, |_| true)
}

/// The add of the word `index` of the code.
fn add_at(gpr: u8, step: i64, index: u64) -> CountedAdd {
    CountedAdd {
        gpr,
        step,
        at: BASE + 4 * index,
    }
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn an_addi_of_a_gpr_from_another_gpr_is_no_step_of_the_loop() {
    let found = counted(&looped(&[addi(3, 4, 4), addi(5, 5, 8)])).expect("a counted loop");
    assert_eq!(found.adds(), [add_at(5, 8, 3)]);
}

/// [PPC-Book1 p:51 s:3.3.8] `addis` adds EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
#[test]
fn an_addis_of_a_gpr_to_itself_steps_the_loop_by_its_shifted_immediate() {
    let found = counted(&looped(&[addis(3, 3, -1)])).expect("a counted loop");
    assert_eq!(found.adds(), [add_at(3, -0x1_0000, 2)]);
}

/// [PPC-Book1 p:51 s:3.3.8] `addis` adds EXTS(SI || 0x0000) to RA, or to 0 when RA is 0.
#[test]
fn an_addis_of_a_gpr_from_another_gpr_is_no_step_of_the_loop() {
    let found = counted(&looped(&[addis(3, 4, 1), addi(5, 5, 8)])).expect("a counted loop");
    assert_eq!(found.adds(), [add_at(5, 8, 3)]);
}

/// `addi r0,r0,4` with RA 0 adds 4 to 0, so it puts 4 into r0 on each
/// pass.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn an_addi_of_r0_with_ra_0_is_no_step_of_the_loop() {
    let found = counted(&looped(&[addi(0, 0, 4), addi(5, 5, 8)])).expect("a counted loop");
    assert_eq!(found.adds(), [add_at(5, 8, 3)]);
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn an_addi_of_0_to_a_gpr_is_no_step_of_the_loop() {
    let found = counted(&looped(&[addi(6, 6, 0), addi(5, 5, 8)])).expect("a counted loop");
    assert_eq!(found.adds(), [add_at(5, 8, 3)]);
}

/// `nop; li r9,4; li r5,1; mtctr r9; loop: addi r3,r3,4; bdnz loop`. The
/// `li r9` is word 1, so the loop's first word is word 2.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
#[test]
fn the_first_word_of_a_counted_loop_is_the_word_after_its_li() {
    let words = [
        PPC_NOP,
        addi(9, 0, 4),
        addi(5, 0, 1),
        mtctr(9),
        addi(3, 3, 4),
        bdnz(4),
    ];
    let found = CountedLoop::at(&words, BASE, 4, |_| true).expect("a counted loop");
    assert_eq!((found.first, found.back, found.passes), (2, 5, 4));
}

/// The address of the add of the counted loop in the lost-mark test.
const LOOP_ADD: u64 = 0x2000;

/// The address of an add after the loop.
const LATER_ADD: u64 = 0x3000;

/// A counted mark that a later add steps by 8 no longer absorbs the
/// loop's add. So it enters the loop again with its one step kept.
#[test]
fn a_counted_mark_that_a_later_add_steps_keeps_its_step_when_it_enters_the_loop_again() {
    let mut gprs = LostGprs::default();
    gprs.set(3, Some(Origins::counted(0, LOOP_ADD).added(8, LATER_ADD)));
    gprs.enter_counted(3, LOOP_ADD);
    assert_eq!(gprs.get(3).map(Origins::steps), Some(Steps::By(8)));
}
