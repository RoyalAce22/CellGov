use super::hypercall_constant_join_tests::{addi, bctr, mtctr, EVERY_UNRESOLVED, WINDOW_RESOLVED};
use super::hypercall_ctr_decrement_tests::{bc, QUIET_SC, SC};
use super::hypercall_entry_tests::word;
use super::hypercall_progression_tests::away_sites;
use super::hypercall_tests::NOP;
use super::*;

/// The ordinals when an indirect branch can enter the window's `nop`, and
/// no word of the second window after its `li r11`.
const NOP_ENTERED: [(u64, Option<u16>); 2] = [(SC, None), (QUIET_SC, Some(77))];

/// 16 bytes below the window's `li r11`. A step of 4 from it reaches the
/// `li r11` after 4 passes, and the window's `nop` after 5.
const BELOW: i16 = 0x2FF0;

/// `bdnz` back `back` bytes.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if the decremented CTR M:63 is not 0.
fn bdnz(back: i16) -> u32 {
    bc(0b10000, -back)
}

/// `blt` to the word `offset` bytes on.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
fn blt(offset: i16) -> u32 {
    bc(0b01100, offset)
}

/// 400 bytes below the window's `nop`. A step of 4 from it reaches the
/// `li r11` after 99 passes, and the `nop` after 100. Both counts take the
/// loop past the most constants that a join keeps.
const FAR_BELOW: i16 = 0x2E74;

/// `li r9,passes; mtctr r9; li r3,BELOW; loop: addi r3,r3,4; bdnz loop`,
/// then `mtctr r3; bctr`.
fn counted_loop(passes: i16) -> Vec<u32> {
    counted_loop_from(BELOW, passes)
}

/// `li r9,passes; mtctr r9; li r3,base; loop: addi r3,r3,4; bdnz loop`,
/// then `mtctr r3; bctr`.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
fn counted_loop_from(base: i16, passes: i16) -> Vec<u32> {
    vec![
        addi(9, 0, passes),
        mtctr(9),
        addi(3, 0, base),
        addi(3, 3, 4),
        bdnz(4),
        mtctr(3),
        bctr(),
    ]
}

/// The loop runs 4 times, so r3 holds at most 16 more than [`BELOW`], the
/// window's `li r11`. The class of a step of 4 holds each word.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_of_4_passes_steps_by_4_enters_no_word_after_a_li_r11() {
    assert_eq!(away_sites(&counted_loop(4)), WINDOW_RESOLVED);
}

/// The loop runs 5 times, so r3 after the loop holds 20 more than
/// [`BELOW`], the window's `nop`.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_after_the_last_pass_of_a_ctr_loop_of_5_passes_enters_the_window_nop() {
    assert_eq!(away_sites(&counted_loop(5)), NOP_ENTERED);
}

/// The loop runs 99 times, more passes than a join keeps constants, so
/// the head drops constants of r3. The drop holds only the sums of the 99
/// passes, the highest the window's `li r11`.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_of_99_passes_drops_enters_no_word_after_a_li_r11() {
    assert_eq!(
        away_sites(&counted_loop_from(FAR_BELOW, 99)),
        WINDOW_RESOLVED
    );
}

/// The loop runs 100 times, so the drop of r3 holds the sum after the
/// last pass, the window's `nop`.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_of_100_passes_drops_enters_the_window_nop() {
    assert_eq!(away_sites(&counted_loop_from(FAR_BELOW, 100)), NOP_ENTERED);
}

/// The `blt` goes to the `bdnz` with the CTR that the code has on entry.
/// So the loop can run any number of times.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_whose_bdnz_a_branch_enters_leaves_every_site_unresolved() {
    let words = [
        addi(3, 0, BELOW),
        blt(20),
        addi(9, 0, 4),
        mtctr(9),
        addi(3, 0, BELOW),
        addi(3, 3, 4),
        bdnz(4),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The `ld` loads the count of the loop, so the loop can run any number
/// of times.
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_of_a_loaded_count_leaves_every_site_unresolved() {
    let load = word(PpuInstruction::Ld {
        rt: 9,
        ra: 4,
        imm: 0,
    });
    let words = [
        addi(3, 0, BELOW),
        load,
        mtctr(9),
        addi(3, 3, 4),
        bdnz(4),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// 4 bytes below the window's `li r11`. A step of 4 from it reaches the
/// `li r11` after 1 pass, and the window's `nop` after 2.
const JUST_BELOW: i16 = 0x2FFC;

/// 32 bytes below the window's `nop`. Two steps of 4 on each of 4 passes
/// reach the `nop`.
const NOP_LESS_32: i16 = 0x2FE4;

/// The low-order bits of the address of the second window's `sc`.
const QUIET_SC_LOW: i16 = 0x4004;

/// A count of 0 gives CTR 0. The `bdnz` decrements it to 2^64 - 1 and
/// branches, so the loop runs until CTR wraps to 0, and the sums of r3
/// wrap back to the second window's `sc`. The scan proves no count, so
/// r3 is lost.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 1a00t decrements CTR, then branches if the decremented CTR M:63 is not 0.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_of_a_count_of_0_leaves_every_site_unresolved() {
    assert_eq!(
        away_sites(&counted_loop_from(QUIET_SC_LOW, 0)),
        EVERY_UNRESOLVED
    );
}

/// The `bdz` branches back when the decremented CTR is 0. From a count
/// of 1 the loop runs twice, so r3 after the loop is the window's `nop`.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 1a01t decrements CTR, then branches if the decremented CTR M:63 is 0.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_that_a_bdz_closes_leaves_every_site_unresolved() {
    let words = [
        addi(9, 0, 1),
        mtctr(9),
        addi(3, 0, JUST_BELOW),
        addi(3, 3, 4),
        bc(0b10010, -4),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The `mtctr r10` in the body puts 5 into CTR on the first pass, so the
/// loop of a count of 1 runs twice, and r3 after the loop is the window's
/// `nop`.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_whose_body_writes_ctr_leaves_every_site_unresolved() {
    let words = [
        addi(9, 0, 1),
        mtctr(9),
        addi(10, 0, 5),
        addi(3, 0, JUST_BELOW),
        addi(3, 3, 4),
        mtctr(10),
        addi(10, 0, 1),
        bdnz(12),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The `ld` replaces the count that the `li r9` gives before the `mtctr`,
/// so the loop can run any number of times.
///
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the 8 bytes at EA into RT.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_whose_li_count_a_load_replaces_leaves_every_site_unresolved() {
    let load = word(PpuInstruction::Ld {
        rt: 9,
        ra: 4,
        imm: 0,
    });
    let words = [
        addi(9, 0, 1),
        load,
        mtctr(9),
        addi(3, 0, JUST_BELOW),
        addi(3, 3, 4),
        bdnz(4),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The body adds 4 to r3 twice on each pass, so r3 after the 4 passes is
/// the window's `nop`. A bound of one step on each pass misses it.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_steps_twice_on_each_pass_leaves_every_site_unresolved() {
    let words = [
        addi(9, 0, 4),
        mtctr(9),
        addi(3, 0, NOP_LESS_32),
        addi(3, 3, 4),
        addi(3, 3, 4),
        bdnz(8),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// `li r9,passes`, `before`, `mtctr r9`, `after`, `li r3,base`, then the
/// `body`, a `bdnz` back to its first word, `mtctr r3` and `bctr`.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
fn counted_loop_of(
    before: &[u32],
    after: &[u32],
    passes: i16,
    base: i16,
    body: &[u32],
) -> Vec<u32> {
    let back = i16::try_from(4 * body.len()).expect("a short body");
    let mut words = vec![addi(9, 0, passes)];
    words.extend(before);
    words.push(mtctr(9));
    words.extend(after);
    words.push(addi(3, 0, base));
    words.extend(body);
    words.extend([bdnz(back), mtctr(3), bctr()]);
    words
}

/// `tw 31,r0,r0`, which traps for all operand values.
///
/// [PPC-Book1 p:62 s:3.3.10] TO bits 0 to 4 select signed less than, signed greater than, equal, unsigned less than and unsigned greater than.
fn trap() -> u32 {
    word(PpuInstruction::Tw {
        to: 31,
        ra: 0,
        rb: 0,
    })
}

/// A word that writes r4 and not r3.
fn other() -> u32 {
    addi(4, 0, 1)
}

/// The loop runs 4 times, and a word that writes r4 comes before the add
/// of r3 in the body. The body still steps r3 once on each pass, so r3
/// holds at most 16 more than [`BELOW`].
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_steps_after_another_body_word_enters_no_word_after_a_li_r11() {
    let words = counted_loop_of(&[], &[], 4, BELOW, &[other(), addi(3, 3, 4)]);
    assert_eq!(away_sites(&words), WINDOW_RESOLVED);
}

/// The loop runs 99 times, so the head drops constants of r3, and a word
/// that writes r4 comes before the add of r3 in the body. The drop still
/// holds the sums of the 99 passes, the highest the window's `li r11`.
///
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA, or to 0 when RA is 0.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_of_99_passes_steps_after_another_body_word_enters_no_word_after_a_li_r11(
) {
    let words = counted_loop_of(&[], &[], 99, FAR_BELOW, &[other(), addi(3, 3, 4)]);
    assert_eq!(away_sites(&words), WINDOW_RESOLVED);
}

/// A word that writes r5 comes between the `li r9` and the `mtctr r9`. It
/// does not write r9, so the count is still 99.
///
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_with_a_word_between_its_li_and_mtctr_enters_no_word_after_a_li_r11(
) {
    let words = counted_loop_of(&[addi(5, 0, 1)], &[], 99, FAR_BELOW, &[addi(3, 3, 4)]);
    assert_eq!(away_sites(&words), WINDOW_RESOLVED);
}

/// A trap between the `li r9` and the `mtctr r9` can take an interrupt
/// that the program asks for, so the count that the `li` gives does not
/// reach the loop.
///
/// [PPC-Book1 p:62 s:3.3.10] A trap interrupt occurs when any bit of TO is set and the comparison it selects holds.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_with_a_trap_between_its_li_and_mtctr_leaves_every_site_unresolved()
{
    let words = counted_loop_of(&[trap()], &[], 99, FAR_BELOW, &[addi(3, 3, 4)]);
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// A trap between the `mtctr r9` and the head of the loop takes the same
/// interrupt.
///
/// [PPC-Book1 p:62 s:3.3.10] A trap interrupt occurs when any bit of TO is set and the comparison it selects holds.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_with_a_trap_between_its_mtctr_and_head_leaves_every_site_unresolved(
) {
    let words = counted_loop_of(&[], &[trap()], 99, FAR_BELOW, &[addi(3, 3, 4)]);
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The `blt` goes to the `mtctr r9`, past the `li r9`. So the CTR of the
/// loop is the CTR that the code has on entry on that path, and the loop
/// can run any number of times.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_of_a_ctr_loop_whose_mtctr_a_branch_enters_leaves_every_site_unresolved() {
    let words = [
        addi(3, 0, FAR_BELOW),
        blt(12),
        addi(9, 0, 99),
        NOP,
        mtctr(9),
        addi(3, 3, 4),
        bdnz(4),
        mtctr(3),
        bctr(),
    ];
    assert_eq!(away_sites(&words), EVERY_UNRESOLVED);
}

/// The loop runs 4095 times, so r3 holds 4096 values, the most that a
/// counted drop names one by one. Each is below 0, so no value is a word
/// of the code.
///
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_ctr_loop_of_4095_passes_drops_enters_no_word_after_a_li_r11() {
    let words = counted_loop_from(i16::MIN, 4095);
    assert_eq!(away_sites(&words), WINDOW_RESOLVED);
}
