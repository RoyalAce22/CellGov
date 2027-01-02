//! Tests how the constants and descriptor TOCs that a join merges in a GPR or LR
//! reach hypercall sites.
//!
//! Facts: `lv2.ppu.descriptor_call_layout`.

use super::hypercall_ctr_decrement_tests::{bc, quiet, window, QUIET_SC, SC, VECTOR};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, pointers, word, Segment};
use super::hypercall_join_drop_tests::RAISED_LIMIT;
use super::hypercall_tests::KERNEL;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;

/// The real address of the window's `nop`, after its `li r11`.
const NOP_REAL: u16 = 0x3004;

/// The real address of the window's `li r11`.
const WINDOW_REAL: u16 = 0x3000;

/// A real address with no word of the code at it.
pub(super) const NOWHERE: u16 = 0x5000;

/// A word that runs only in virtual mode: no real-mode word reaches it.
const OUTSIDE: u64 = KERNEL + 0x5000;

/// The ordinals when a path enters the window's `nop` with r11 unset.
const WINDOW_UNRESOLVED: [(u64, Option<u16>); 2] = [(SC, None), (QUIET_SC, Some(77))];

/// `lis rt,0; ori rt,rt,value`.
pub(super) fn build(rt: u8, value: u16) -> [u32; 2] {
    [
        word(PpuInstruction::Addis { rt, ra: 0, imm: 0 }),
        word(PpuInstruction::Ori {
            ra: rt,
            rs: rt,
            imm: value,
        }),
    ]
}

/// `lis rt,0x8000; rldicr rt,rt,32,31; ori rt,rt,value`, which builds
/// the kernel address `KERNEL + value`.
///
/// [PPC-Book1 p:51 s:3.3.8] `addis` adds EXTS(SI || 0x0000) to 0 when RA is 0.
/// [PPC-Book1 p:72 s:3.3.12.1] `rldicr` rotates RS left by SH and ANDs it with MASK(0, ME).
fn build_kernel(rt: u8, value: u16) -> [u32; 3] {
    [
        word(PpuInstruction::Addis {
            rt,
            ra: 0,
            imm: i16::MIN,
        }),
        word(PpuInstruction::Rldicr {
            ra: rt,
            rs: rt,
            sh: 32,
            me: 31,
            rc: false,
        }),
        word(PpuInstruction::Ori {
            ra: rt,
            rs: rt,
            imm: value,
        }),
    ]
}

/// `blt` over the next `words` words: a `bc` on CR bit 0.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
pub(super) fn skip(words: i16) -> u32 {
    bc(0b01100, 4 * (words + 1))
}

/// Targets for one CTR or LR writer. The image already names built
/// constants, so check the writer's targets to isolate the join.
fn targets_of(at: u64, words: &[u32], writer: u32) -> BTreeSet<u64> {
    let index = words
        .iter()
        .position(|&raw| raw == writer)
        .expect("the code holds the writer");
    let code = Code::new(vec![CodeSegment {
        vaddr: at,
        words: words.to_vec(),
    }]);
    let mut bound = indirect_entries(&[], &[], &code).expect("the code holds no jump table");
    bound
        .targets
        .remove(&(at + 4 * index as u64))
        .unwrap_or_default()
}

pub(super) fn addi(rt: u8, ra: u8, imm: i16) -> u32 {
    word(PpuInstruction::Addi { rt, ra, imm })
}

pub(super) fn mtctr(rs: u8) -> u32 {
    word(PpuInstruction::Mtctr { rs })
}

fn mtlr(rs: u8) -> u32 {
    word(PpuInstruction::Mtlr { rs })
}

pub(super) fn mflr(rt: u8) -> u32 {
    word(PpuInstruction::Mflr { rt })
}

pub(super) fn bctr() -> u32 {
    word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: false,
    })
}

/// `b` with the displacement `offset`.
fn b(offset: i32) -> u32 {
    word(PpuInstruction::B {
        offset,
        aa: false,
        link: false,
    })
}

/// The ordinals with the window, the second window and `words` at `at`.
pub(super) fn sites(at: u64, words: &[u32]) -> Vec<(u64, Option<u16>)> {
    let segments: [Segment; 3] = [code(at, words), window(&[]), quiet()];
    ordinals(0, &segments)
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_real_mode_bctr_of_a_gpr_that_a_branch_brings_to_its_mtctr_enters_that_constant() {
    let mut words = build(3, NOP_REAL).to_vec();
    words.push(skip(2));
    words.extend(build(3, NOWHERE));
    words.extend([mtctr(3), bctr()]);
    assert_eq!(
        targets_of(VECTOR, &words, mtctr(3)),
        BTreeSet::from([NOP_REAL, NOWHERE].map(u64::from))
    );
    assert_eq!(sites(VECTOR, &words), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_real_mode_blr_of_an_lr_that_a_branch_brings_enters_that_constant() {
    let mut words = build(3, NOP_REAL).to_vec();
    words.extend([mtlr(3), skip(3)]);
    words.extend(build(4, NOWHERE));
    words.extend([mtlr(4), PPC_BLR]);
    assert_eq!(
        targets_of(VECTOR, &words, mtlr(3)),
        BTreeSet::from([u64::from(NOP_REAL)])
    );
    assert_eq!(sites(VECTOR, &words), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_real_mode_bctr_of_a_gpr_stepped_after_a_join_enters_the_step_of_each_constant() {
    let mut words = build(3, WINDOW_REAL).to_vec();
    words.push(skip(2));
    words.extend(build(3, NOWHERE));
    words.extend([addi(3, 3, 4), mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:82 s:3.3.13] `mflr` copies LR into RT.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_real_mode_blr_of_an_lr_stepped_after_a_join_enters_the_step_of_each_constant() {
    let mut words = build(3, WINDOW_REAL).to_vec();
    words.extend([mtlr(3), skip(3)]);
    words.extend(build(4, NOWHERE));
    words.extend([mtlr(4), mflr(5), addi(5, 5, 4), mtlr(5), PPC_BLR]);
    assert_eq!(sites(VECTOR, &words), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
#[test]
fn a_real_mode_bctr_of_a_gpr_that_a_later_branch_brings_enters_the_step_of_that_constant() {
    let mut words = vec![b(16), addi(3, 3, 4), mtctr(3), bctr()];
    words.extend(build(3, WINDOW_REAL));
    words.push(b(-20));
    assert_eq!(sites(VECTOR, &words), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_virtual_mode_bctr_of_a_gpr_stepped_after_a_join_enters_the_step_of_each_constant() {
    // A code pointer enters `OUTSIDE` in virtual mode.
    let mut words = build_kernel(3, WINDOW_REAL).to_vec();
    words.push(skip(3));
    words.extend(build_kernel(3, NOWHERE));
    words.extend([addi(3, 3, 4), mtctr(3), bctr()]);
    let segments = [
        code(OUTSIDE, &words),
        window(&[]),
        quiet(),
        pointers(&[OUTSIDE]),
    ];
    assert_eq!(ordinals(0, &segments), WINDOW_UNRESOLVED);
}

/// The ordinals when an indirect branch can reach an address that the
/// scan does not know.
pub(super) const EVERY_UNRESOLVED: [(u64, Option<u16>); 2] = [(SC, None), (QUIET_SC, None)];

/// `lis r3,0; ori r3,r3,start; loop: addi r3,r3,0x10; blt loop`, with
/// the window's `nop` in r3 after the twentieth pass.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
/// [PPC-Book1 p:51 s:3.3.8] `addi` adds EXTS(SI) to RA.
pub(super) fn twenty_pass_loop() -> Vec<u32> {
    let mut words = build(3, NOP_REAL - 0x10 * 20).to_vec();
    words.extend([addi(3, 3, 0x10), bc(0b01100, -4)]);
    words
}

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_loop_steps_past_the_join_limit_leaves_every_site_unresolved() {
    let mut words = twenty_pass_loop();
    words.extend([mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_blr_of_a_gpr_that_a_loop_steps_past_the_join_limit_leaves_every_site_unresolved() {
    let mut words = twenty_pass_loop();
    words.extend([mtlr(3), PPC_BLR]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_loop_marks_lost_before_a_later_join_leaves_every_site_unresolved() {
    // The second join can keep all incoming constants and still receive
    // the lost mark from the loop.
    let mut words = twenty_pass_loop();
    words.extend([skip(0), mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_blr_of_an_lr_that_a_loop_marks_lost_before_a_later_join_leaves_every_site_unresolved() {
    // The second join receives the mark through LR, even though the
    // constants fit its raised bound.
    let mut words = twenty_pass_loop();
    words.extend([mtlr(3), skip(0), PPC_BLR]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:51 s:3.3.8] `addis` adds EXTS(SI || 0x0000) to 0 when RA is 0.
/// [PPC-Book1 p:66 s:3.3.11] `ori` ORs RS with UI and places the result into RA.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_a_build_rewrites_after_a_loop_marks_it_lost_keeps_the_sites_resolved() {
    let mut words = twenty_pass_loop();
    words.extend(build(3, NOWHERE));
    words.extend([mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED);
}

/// The most constants that a join keeps in one register when its bound
/// does not rise.
pub(super) const JOIN_LIMIT: u16 = 16;

/// The ordinals when no indirect branch reaches the window's `nop`.
pub(super) const WINDOW_RESOLVED: [(u64, Option<u16>); 2] = [(SC, Some(75)), (QUIET_SC, Some(77))];

/// `writers` builds of r3, each of its own constant, with `tail` after
/// each build and then a `blt` to the word after the last `blt`.
///
/// [PPC-Book1 p:20 s:2.4.1] BO 011at branches if the CR bit is 1 and does not decrement CTR.
pub(super) fn writers(writers: u16, tail: &[u32]) -> Vec<u32> {
    let per_writer = u16::try_from(tail.len()).expect("a short tail") + 3;
    let mut words = Vec::new();
    for writer in 0..writers {
        words.extend(build(3, NOWHERE + 0x10 * writer));
        words.extend_from_slice(tail);
        let later = i16::try_from((writers - 1 - writer) * per_writer).expect("a short skip");
        words.push(skip(later));
    }
    words
}

/// `count` `mtlr` words that each write their own constant into LR,
/// with a `blt` after each to the word after the last `blt`.
pub(super) fn lr_writers(count: u16) -> Vec<u32> {
    writers(count, &[mtlr(3)])
}

/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_blr_that_more_lr_writers_reach_than_the_raised_limit_leaves_every_site_unresolved() {
    // With 65 writers, the join keeps 16 constants because its bound
    // does not rise.
    let mut words = lr_writers(RAISED_LIMIT + 1);
    words.push(PPC_BLR);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_blr_that_as_many_lr_writers_reach_as_the_join_limit_keeps_the_sites_resolved() {
    let mut words = lr_writers(JOIN_LIMIT);
    words.push(PPC_BLR);
    assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED);
}

/// [PPC-Book1 p:24 s:2.4] `b` and `bc` reach CIA + EXTS(displacement), or EXTS(displacement) when AA = 1.
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn a_join_takes_a_second_constant_of_one_lr_writer_that_fills_the_lr_to_the_join_limit() {
    // The same `mtlr r4` supplies the final two constants to the join.
    let first = NOWHERE + 0x10 * JOIN_LIMIT;
    let second = first + 0x10;
    let mut words = lr_writers(JOIN_LIMIT - 2);
    // The `blt` skips the `blr` into the first build.
    words.extend([skip(1), PPC_BLR]);
    words.extend(build(4, first));
    // Each branch goes back four words: the `blt` to the `blr`, then the
    // `b` to the `mtlr`.
    words.extend([mtlr(4), bc(0b01100, -16)]);
    words.extend(build(4, second));
    words.push(b(-16));
    assert_eq!(
        targets_of(VECTOR, &words, mtlr(4)),
        BTreeSet::from([first, second].map(u64::from))
    );
    assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED);
}

/// The address of the data segment that holds the descriptors.
pub(super) const DESCRIPTORS: u64 = KERNEL + 0x2_0000;

/// The bytes of a function descriptor for the word at `entry` with the
/// TOC `toc`.
///
/// [OFW-4.93 lv2_kernel a:0x80000000002765e4-0x8000000000276600] A descriptor call loads r2 from the descriptor's second doubleword.
pub(super) fn descriptor(entry: u64, toc: u64) -> Vec<u8> {
    [entry, toc, 0]
        .iter()
        .flat_map(|doubleword| doubleword.to_be_bytes())
        .collect()
}

/// [PPC-Book1 p:24 s:2.4] A branch alters only CTR and LR, so r2 at the target is r2 at the branch.
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_bctr_of_an_r2_with_more_tocs_than_the_raised_limit_at_a_join_enters_each_toc() {
    // Every TOC is already named in the image. The last case places the
    // window's `nop` at one of those TOCs.
    let words = [skip(0), mtctr(2), bctr()];
    let census = |last: u16| {
        let descriptors: Vec<u8> = (0..RAISED_LIMIT)
            .map(|toc| NOWHERE + 0x10 * toc)
            .chain([last])
            .flat_map(|toc| descriptor(VECTOR, u64::from(toc)))
            .collect();
        let segments = [
            code(VECTOR, &words),
            window(&[]),
            quiet(),
            data_bytes(DESCRIPTORS, descriptors),
        ];
        ordinals(0, &segments)
    };
    assert_eq!(census(NOWHERE + 0x10 * RAISED_LIMIT), WINDOW_RESOLVED);
    assert_eq!(census(NOP_REAL), WINDOW_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_more_paths_bring_than_the_raised_limit_leaves_every_site_unresolved() {
    // With 65 paths, the join keeps 16 constants because its bound
    // does not rise.
    let mut words = writers(RAISED_LIMIT + 1, &[]);
    words.extend([mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_as_many_paths_bring_as_the_join_limit_keeps_the_sites_resolved() {
    let mut words = writers(JOIN_LIMIT, &[]);
    words.extend([mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED);
}

/// [PPC-Book1 p:81 s:3.3.13] `mtlr` and `mtctr` copy RS into LR or CTR.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_a_gpr_that_one_path_brings_at_the_join_limit_keeps_the_sites_resolved() {
    // One path carries all 16 constants from the first join into the second.
    let mut words = writers(JOIN_LIMIT, &[]);
    words.extend([skip(0), mtctr(3), bctr()]);
    assert_eq!(sites(VECTOR, &words), WINDOW_RESOLVED);
}

/// [PPC-Book1 p:82 s:3.3.13] `mflr` copies LR into RT.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_bctr_of_an_mflr_copy_of_an_lr_past_the_raised_limit_leaves_every_site_unresolved() {
    let mut words = lr_writers(RAISED_LIMIT + 1);
    words.extend([mflr(5), mtctr(5), bctr()]);
    assert_eq!(sites(VECTOR, &words), EVERY_UNRESOLVED);
}
