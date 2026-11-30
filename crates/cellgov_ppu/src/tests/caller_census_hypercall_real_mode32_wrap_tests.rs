use super::hypercall_constant_join_tests::{descriptor, DESCRIPTORS};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word, Segment};
use super::hypercall_exit_toc_tests::{lv1_returns, translated_past};
use super::hypercall_real_mode_switch_tests::{mtmsr, mtmsrd, mtspr, window, OUTSIDE, RFID, SC};
use super::hypercall_tests::{b, li, KERNEL, NOP};
use super::*;
use crate::hypercall_cfg::{leaves_in_real_mode32, Code, CodeSegment};
use cellgov_ps3_abi::hw::ppc_isa::{PPC_BLR, PPC_SC_1};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_SF, SPR_SRR0, SPR_SRR1};
use std::collections::BTreeSet;

/// The kernel address of the word at the real address 0xFFFF_FFF0.
const TOP: u64 = KERNEL | 0xFFFF_FFF0;

/// `sc; blr; li r11,3; b` back to the `sc`, at `vaddr`. The `sc` has one
/// path in 64-bit mode, from the `b`, and that path loads 3.
fn site(vaddr: u64) -> Segment {
    code(vaddr, &[PPC_SC_1, PPC_BLR, li(11, 3), b(-12)])
}

/// `ba` to EXTS(`displacement`).
fn ba(displacement: i32) -> u32 {
    word(PpuInstruction::B {
        offset: displacement,
        aa: true,
        link: false,
    })
}

/// The census of [`site`] at `vaddr`, with `other` as a second segment.
fn census(vaddr: u64, other: Option<Segment>) -> Vec<(u64, Option<u16>)> {
    let mut segments = vec![site(vaddr)];
    segments.extend(other);
    ordinals(0, &segments)
}

/// The word at the real address 0xFFFF_FFFC loads `number` into r11. In
/// 32-bit real mode it falls through to the `sc` at the real address 0.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_word_above_4_gib_at_real_0xffff_fffc_falls_through_to_real_0_in_32_bit_real_mode() {
    let wrap = |number: i16| Some(code(KERNEL | 0xFFFF_FFF8, &[NOP, li(11, number)]));
    assert_eq!(census(KERNEL, None), [(KERNEL, Some(3))]);
    assert_eq!(census(KERNEL, wrap(3)), [(KERNEL, Some(3))]);
    assert_eq!(census(KERNEL, wrap(7)), [(KERNEL, None)]);
}

/// The `ba` above 4 GiB reaches EXTS(-0x10) in 64-bit mode, and the low
/// word 0xFFFF_FFF0 in 32-bit real mode, where the `sc` is.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_negative_ba_above_4_gib_reaches_its_low_word_in_32_bit_real_mode() {
    let branch = |number: i16| Some(code(KERNEL | 0x1000, &[li(11, number), ba(-0x10)]));
    assert_eq!(census(TOP, None), [(TOP, Some(3))]);
    assert_eq!(census(TOP, branch(3)), [(TOP, Some(3))]);
    assert_eq!(census(TOP, branch(7)), [(TOP, None)]);
}

/// The `b` at the real address 0x14 reaches 0x14 - 0x24 below the
/// segment in 64-bit mode, and wraps to 0xFFFF_FFF0 in 32-bit real mode.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_relative_branch_above_4_gib_wraps_below_real_0_in_32_bit_real_mode() {
    let branch = |number: i16| Some(code(KERNEL | 0x10, &[li(11, number), b(-0x24)]));
    assert_eq!(census(TOP, None), [(TOP, Some(3))]);
    assert_eq!(census(TOP, branch(3)), [(TOP, Some(3))]);
    assert_eq!(census(TOP, branch(7)), [(TOP, None)]);
}

/// The code of `segments`, each a start address and its words.
fn code_of(segments: &[(u64, &[u32])]) -> Code {
    Code::new(
        segments
            .iter()
            .map(|&(vaddr, words)| CodeSegment {
                vaddr,
                words: words.to_vec(),
            })
            .collect(),
    )
}

/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
#[test]
fn a_32_bit_real_mode_wrap_to_an_unheld_real_0_leaves_the_code() {
    let start = KERNEL | 0xFFFF_FFF8;
    let lone = code_of(&[(start, &[NOP, NOP])]);
    let held = code_of(&[(start, &[NOP, NOP]), (KERNEL, &[NOP])]);
    let stops = code_of(&[(start, &[NOP, b(-4)])]);
    let from = BTreeSet::from([start]);
    assert!(leaves_in_real_mode32(&lone, &from, false));
    assert!(!leaves_in_real_mode32(&lone, &BTreeSet::new(), false));
    assert!(leaves_in_real_mode32(&lone, &BTreeSet::new(), true));
    assert!(!leaves_in_real_mode32(&held, &from, false));
    assert!(!leaves_in_real_mode32(&stops, &from, false));
}

/// A word above 4 GiB at a real address above 4 GiB runs only in 64-bit
/// mode, so it has no step in 32-bit real mode. Neither its fall-through
/// nor its `b` has a step other than the 64-bit step.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode, the low-order 32 bits of the 64-bit result comprise the effective address.
#[test]
fn a_word_at_a_real_address_above_4_gib_has_no_32_bit_real_mode_step() {
    let start = KERNEL | 0x1_FFFF_FFF8;
    let from = BTreeSet::from([start]);
    let falls = code_of(&[(start, &[NOP, NOP])]);
    let branches = code_of(&[(start, &[b(0x10)])]);
    assert!(!leaves_in_real_mode32(&falls, &from, false));
    assert!(!leaves_in_real_mode32(&branches, &from, false));
}

/// A `b` that wraps below the real address 0 has a 32-bit real mode step
/// to the real address of its low word, which no segment holds. A `b` to
/// a target whose real address is its low word has no such step: the
/// 64-bit step reaches that real address.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_branch_to_the_real_address_of_its_own_low_word_has_no_32_bit_real_mode_step() {
    let same_start = KERNEL | 0xFFFF_FFF8;
    let same = code_of(&[(same_start, &[b(-8)])]);
    let wrap_start = KERNEL | 0x10;
    let wraps = code_of(&[(wrap_start, &[b(-0x20)])]);
    assert!(!leaves_in_real_mode32(
        &same,
        &BTreeSet::from([same_start]),
        false
    ));
    assert!(leaves_in_real_mode32(
        &wraps,
        &BTreeSet::from([wrap_start]),
        false
    ));
}

/// A `bclr` that the 32-bit walk reaches can enter any word in 32-bit
/// mode, also a word that the walk does not reach.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
#[test]
fn an_indirect_branch_in_32_bit_mode_lets_any_word_leave_the_code() {
    let wrap = (KERNEL | 0xFFFF_FFF8, [NOP, NOP].as_slice());
    let from = BTreeSet::from([KERNEL | 0x2000]);
    let indirect = code_of(&[(KERNEL | 0x2000, &[PPC_BLR]), wrap]);
    let direct = code_of(&[(KERNEL | 0x2000, &[b(0)]), wrap]);
    assert!(leaves_in_real_mode32(&indirect, &from, false));
    assert!(!leaves_in_real_mode32(&direct, &from, false));
}

/// The `mtmsr` at 0x1000 runs in 32-bit mode and clears MSR\[IR\]. The
/// next word runs in 32-bit real mode at the real address 0x1004, which
/// only the word above 4 GiB holds. Its `b` wraps below the real address
/// 0 to a real address that no segment holds.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn the_32_bit_walk_goes_on_at_the_real_address_of_an_unheld_step() {
    let switch: (u64, &[u32]) = (0x1000, &[mtmsr(3, false)]);
    let wraps = code_of(&[switch, (KERNEL | 0x1004, &[b(-0x2000)])]);
    let stays = code_of(&[switch, (KERNEL | 0x1004, &[b(0)])]);
    let from = BTreeSet::from([0x1000]);
    assert!(leaves_in_real_mode32(&wraps, &from, false));
    assert!(!leaves_in_real_mode32(&stays, &from, false));
}

/// The `b` after the `mtmsr` runs in 32-bit real mode and goes to the
/// real address 0x1014, which only the word above 4 GiB holds. That
/// word's `b` wraps below the real address 0 to a real address that no
/// segment holds.
///
/// [PPC-Book3 p:91 s:8.3] `mtmsr` with L = 0 sets MSR\[IR\] from RS and does not alter the high-order 32 bits of the MSR.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn the_32_bit_walk_goes_on_at_the_real_address_of_an_unheld_branch_target() {
    let switch: (u64, &[u32]) = (0x1000, &[mtmsr(3, false), b(0x10)]);
    let wraps = code_of(&[switch, (KERNEL | 0x1014, &[b(-0x2000)])]);
    let stays = code_of(&[switch, (KERNEL | 0x1014, &[b(0)])]);
    let from = BTreeSet::from([0x1000]);
    assert!(leaves_in_real_mode32(&wraps, &from, false));
    assert!(!leaves_in_real_mode32(&stays, &from, false));
}

/// The window's site, with a function at [`OUTSIDE`]. The function runs
/// `li r3,MSR_IR|MSR_DR; bl` to a routine, then `mtmsrd r2`, then branches
/// to the path past the window's `blr`. A descriptor gives the function a
/// TOC with MSR\[SF\] and MSR\[IR\] at 1.
///
/// The routine runs `rfid` with SRR0 = 0xFFFF_FFF8 and SRR1 = 0. That
/// enters, in 32-bit real mode, the word above 4 GiB at the real address
/// 0xFFFF_FFF8. The word after it wraps to the real address 0. A segment
/// holds a word there when `real_0` is set. In 64-bit mode that word
/// falls through to a held `b .`.
fn rfid_wrap_site(real_0: bool) -> Vec<(u64, Option<u16>)> {
    let routine = OUTSIDE + 0x200;
    let call = word(PpuInstruction::B {
        offset: 0x200 - 4,
        aa: false,
        link: true,
    });
    let past = word(PpuInstruction::B {
        offset: i32::try_from((SC + 8).wrapping_sub(OUTSIDE + 12).cast_signed())
            .expect("a near branch"),
        aa: false,
        link: false,
    });
    let mask = li(3, i16::try_from(MSR_IR | MSR_DR).expect("low MSR bits"));
    let toc = MSR_SF | 0x1000 | MSR_IR;
    let leave = [
        li(5, -8),
        mtspr(SPR_SRR0, 5),
        li(4, 0),
        mtspr(SPR_SRR1, 4),
        RFID,
    ];
    let [early, late] = lv1_returns();
    let mut segments = vec![
        code(OUTSIDE, &[mask, call, mtmsrd(2, false), past]),
        code(routine, &leave),
        code(KERNEL | 0xFFFF_FFF8, &[NOP, NOP, b(0)]),
        window(76),
        translated_past(),
        early,
        late,
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, toc)),
    ];
    if real_0 {
        segments.push(code(KERNEL, &[b(0)]));
    }
    ordinals(0, &segments)
}

/// Code at a real address that no segment holds can write r2 and return
/// through LR to the word after the call. So the `mtmsrd r2` there can
/// clear MSR\[IR\].
///
/// [PPC-Book3 p:13 s:2.3] `rfid` fetches from 32 zeros || SRR0 32:61 || 0b00 when SF = 0 in the new MSR.
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn a_32_bit_real_mode_wrap_out_of_the_held_code_marks_the_return_point() {
    assert_eq!(rfid_wrap_site(true), [(SC, Some(75))]);
    assert_eq!(rfid_wrap_site(false), [(SC, None)]);
}

/// The word at 0xFFFF_FFFC is at or below 4 GiB. Its wrap to the word at
/// 0 and the target of its `ba` are plain 32-bit steps. Neither is a step
/// of 32-bit real mode. So the word at the kernel address of the real
/// address 0 is no successor of it. The word at the kernel address of the
/// real address 0xFFFF_FFF0 is no target of its `ba`.
///
/// [PPC-Book1 p:15 s:1.12] In 32-bit mode the effective address arithmetic wraps from 2^32 - 1 to 0.
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
#[test]
fn a_word_at_the_last_low_word_has_no_successor_at_a_kernel_address() {
    let last_low = Some(code(0xFFFF_FFF8, &[NOP, li(11, 7)]));
    assert_eq!(census(KERNEL, last_low), [(KERNEL, Some(3))]);
    let branch = Some(code(0xFFFF_FFF8, &[li(11, 7), ba(-0x10)]));
    assert_eq!(census(TOP, branch), [(TOP, Some(3))]);
    let start = 0xFFFF_FFFC;
    let lone = code_of(&[(start, &[NOP])]);
    assert!(!leaves_in_real_mode32(
        &lone,
        &BTreeSet::from([start]),
        false
    ));
}

/// The `ba` at 0x1000 is at or below 4 GiB, so it runs in 32-bit mode as
/// well as in 64-bit mode. It reaches EXTS(-0x10) in 64-bit mode, and the
/// low word 0xFFFF_FFF0 in 32-bit mode, where the `sc` is.
///
/// [PPC-Book1 p:20 s:2.4.1] In 32-bit mode a branch sets the high-order 32 bits of its target address to 0.
#[test]
fn a_negative_ba_at_a_low_address_reaches_its_low_word_in_32_bit_mode() {
    let branch = |number: i16| Some(code(0x1000, &[li(11, number), ba(-0x10)]));
    assert_eq!(census(0xFFFF_FFF0, None), [(0xFFFF_FFF0, Some(3))]);
    assert_eq!(census(0xFFFF_FFF0, branch(3)), [(0xFFFF_FFF0, Some(3))]);
    assert_eq!(census(0xFFFF_FFF0, branch(7)), [(0xFFFF_FFF0, None)]);
}
