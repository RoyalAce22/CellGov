use super::hypercall_constant_join_tests::{bctr, descriptor, mtctr, DESCRIPTORS};
use super::hypercall_ctr_decrement_tests::bc;
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word, Segment};
use super::hypercall_real_mode_switch_tests::{
    lis_sf, mtmsrd, mtspr, ori, shift_left, window, OUTSIDE, RFID, SC,
};
use super::hypercall_tests::li;
use super::hypercall_unfollowed_write_tests::mfmsr;
use super::hypercall_written_r2_tests::andc;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_SF, SPR_SRR0, SPR_SRR1};
use cellgov_ps3_abi::lv1::dispatch::{HRFID_EARLY_LR, HRFID_LR};

/// A TOC with MSR\[SF\] and MSR\[IR\] at 1, so an `mtmsrd` of it keeps
/// the mode.
const TOC_IR: u64 = MSR_SF | 0x1000 | MSR_IR;

/// The first word of the routine that the function calls.
const LEAF: u64 = OUTSIDE + 0x200;

/// A kernel address that no segment holds, at any of its real addresses.
const UNHELD: u64 = OUTSIDE + 0x1200;

/// The low address that the window's `ba` branches to.
const BA_TARGET: u64 = 0x3004;

/// A segment at the low address of the window's `ba` that runs `b .`.
///
/// With MSR\[IR\] at 1 the `ba` goes to this word, so the path past the
/// window's `blr` stays in the code. In real mode the `ba` also reaches
/// the window's `nop`, at the same real address.
///
/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
pub(super) fn translated_past() -> Segment {
    code(BA_TARGET, &[branch(BA_TARGET, BA_TARGET, false)])
}

/// The segments at the two LRs that lv1's return from a hypercall can
/// leave, [`HRFID_EARLY_LR`] and [`HRFID_LR`], that each run `b .`.
///
/// The window's `blr` after its `sc` can go to either, so the path past
/// that `blr` stays in the code.
pub(super) fn lv1_returns() -> [Segment; 2] {
    [HRFID_EARLY_LR, HRFID_LR].map(|at| code(at, &[branch(at, at, false)]))
}

/// A branch at `from` to `to`, which links when `link` is set.
fn branch(from: u64, to: u64, link: bool) -> u32 {
    word(PpuInstruction::B {
        offset: i32::try_from(to.wrapping_sub(from).cast_signed()).expect("a near branch"),
        aa: false,
        link,
    })
}

/// `li r3,MSR_IR|MSR_DR`.
fn mask() -> u32 {
    li(3, i16::try_from(MSR_IR | MSR_DR).expect("low MSR bits"))
}

/// `li r5,1; rldicr r5,r5,63,0; ori r5,r5,low`, which builds the kernel
/// address with the low bits `low`.
fn kernel_address(low: u64) -> [u32; 3] {
    [li(5, 1), shift_left(5, 63), ori(5, low)]
}

/// The window's site, with a function at [`OUTSIDE`] that runs
/// `li r3,MSR_IR|MSR_DR; bl LEAF; mtmsrd r2` and then branches to the path
/// past the window's `blr`. The routine at [`LEAF`] runs `leaf`.
///
/// A descriptor with the TOC [`TOC_IR`] names [`OUTSIDE`]. The TOC sets
/// MSR\[IR\], so the `mtmsrd` keeps the mode when r2 holds the TOC.
fn call_site(leaf: &[u32]) -> Vec<(u64, Option<u16>)> {
    call_site_with(leaf, &[])
}

/// The site of [`call_site`], with `functions` also named by descriptors
/// with the TOC [`TOC_IR`].
fn call_site_with(leaf: &[u32], functions: &[u64]) -> Vec<(u64, Option<u16>)> {
    let words = [
        mask(),
        branch(OUTSIDE + 4, LEAF, true),
        mtmsrd(2, false),
        branch(OUTSIDE + 12, SC + 8, false),
    ];
    let descriptors = std::iter::once(OUTSIDE)
        .chain(functions.iter().copied())
        .flat_map(|first| descriptor(first, TOC_IR))
        .collect();
    let [early, late] = lv1_returns();
    let segments = [
        code(OUTSIDE, &words),
        code(LEAF, leaf),
        window(76),
        translated_past(),
        early,
        late,
        data_bytes(DESCRIPTORS, descriptors),
    ];
    ordinals(0, &segments)
}

/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_toc_after_a_call_to_a_routine_that_returns_to_its_caller_keeps_the_mode() {
    assert_eq!(call_site(&[li(4, 0), PPC_BLR]), [(SC, Some(75))]);
}

/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_named_routine_that_tail_branches_out_of_the_code_can_enter_real_mode(
) {
    let leaf = [branch(LEAF, UNHELD, false)];
    assert_eq!(call_site_with(&leaf, &[LEAF]), [(SC, None)]);
}

/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_tail_branches_out_of_the_code_can_enter_real_mode(
) {
    assert_eq!(call_site(&[branch(LEAF, UNHELD, false)]), [(SC, None)]);
}

/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_with_a_conditional_branch_out_of_the_code_can_enter_real_mode(
) {
    let offset = i16::try_from(UNHELD - LEAF).expect("a near branch");
    assert_eq!(call_site(&[bc(0b01100, offset), PPC_BLR]), [(SC, None)]);
}

/// A case of a routine that ends in a `bcctr`: its name, the routine's
/// words, the other functions that descriptors name, and the site's
/// number.
type BctrRow<'a> = (&'a str, Vec<u32>, &'a [u64], Option<u16>);

/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_bctrs_keeps_the_mode_only_for_a_held_target() {
    let to = |target: u64| [&kernel_address(target & 0xFFFF)[..], &[mtctr(5), bctr()]].concat();
    let ld = |rt: u8| word(PpuInstruction::Ld { rt, ra: 9, imm: 0 });
    let held = [to(LEAF + 20), vec![PPC_BLR]].concat();
    // The `bc` skips the constant, so r5 holds it or the loaded value.
    let joined = [vec![ld(5), bc(0b01100, 16)], to(LEAF + 28), vec![PPC_BLR]].concat();
    // A function named at LEAF + 4 calls through a CTR that no word writes
    // and then loops. Only its own return point takes the mark.
    let bctrl = word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: true,
    });
    let linked = vec![PPC_BLR, bctrl, branch(LEAF + 8, LEAF + 8, false)];
    let rows: [BctrRow<'_>; 6] = [
        ("a held constant", held, &[], Some(75)),
        ("a held constant or a loaded value", joined, &[], None),
        ("a linking bctrl elsewhere", linked, &[LEAF + 4], Some(75)),
        ("a loaded value", vec![ld(0), mtctr(0), bctr()], &[], None),
        ("an unheld constant", to(UNHELD), &[], None),
        ("an unwritten CTR", vec![bctr()], &[], None),
    ];
    for (case, leaf, functions, site) in rows {
        assert_eq!(call_site_with(&leaf, functions), [(SC, site)], "{case}");
    }
}

/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00.
/// [PPC-Book1 p:81 s:3.3.13] `mtlr` copies RS into LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_blrs_out_of_the_code_can_enter_real_mode() {
    let mut leaf = kernel_address(UNHELD & 0xFFFF).to_vec();
    leaf.extend([word(PpuInstruction::Mtlr { rs: 5 }), PPC_BLR]);
    assert_eq!(call_site(&leaf), [(SC, None)]);
}

/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_rfids_out_of_the_code_can_enter_real_mode() {
    let mut leaf = kernel_address(UNHELD & 0xFFFF).to_vec();
    leaf.extend([
        mtspr(SPR_SRR0, 5),
        lis_sf(4),
        ori(4, MSR_IR),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    assert_eq!(call_site(&leaf), [(SC, None)]);
}

/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_switches_to_real_mode_out_of_the_code_can_enter_real_mode(
) {
    let mut leaf = kernel_address(UNHELD & 0xFFFF).to_vec();
    leaf.extend([mtspr(SPR_SRR0, 5), lis_sf(4), mtspr(SPR_SRR1, 4), RFID]);
    assert_eq!(call_site(&leaf), [(SC, None)]);
}

/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_runs_off_the_end_of_the_code_can_enter_real_mode()
{
    assert_eq!(call_site(&[li(4, 0)]), [(SC, None)]);
}

/// [PPC-Book3 p:12 s:2.3.1] `sc` places CIA + 4 into SRR0 and generates a System Call interrupt.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_runs_sc_can_enter_real_mode() {
    let sc = word(PpuInstruction::Sc { lev: 0 });
    assert_eq!(call_site(&[sc, PPC_BLR]), [(SC, None)]);
}

/// The word at [`BRANCHED`], which a function with r2 at the TOC
/// branches to.
const BRANCHED: u64 = OUTSIDE + 0x2000;

/// The function that branches to [`BRANCHED`].
const CLEAN: u64 = OUTSIDE + 0x2100;

/// The window's site, with a function at [`OUTSIDE`] that runs `words`
/// and then `ba` to the low address of [`BRANCHED`]. A function at
/// [`CLEAN`] branches to [`BRANCHED`], which runs `mtmsrd r2` and then
/// branches to the path past the window's `blr`.
///
/// Descriptors with the TOC [`TOC_IR`] name [`OUTSIDE`] and [`CLEAN`].
fn alias_site(words: &[u32]) -> Vec<(u64, Option<u16>)> {
    let low = BRANCHED & 0xFFFF;
    let mut words = words.to_vec();
    words.push(word(PpuInstruction::B {
        offset: i32::try_from(low).expect("a low address"),
        aa: true,
        link: false,
    }));
    let descriptors = [descriptor(OUTSIDE, TOC_IR), descriptor(CLEAN, TOC_IR)].concat();
    let [early, late] = lv1_returns();
    let segments = [
        code(OUTSIDE, &words),
        code(
            BRANCHED,
            &[mtmsrd(2, false), branch(BRANCHED + 4, SC + 8, false)],
        ),
        code(CLEAN, &[branch(CLEAN, BRANCHED, false)]),
        window(76),
        translated_past(),
        early,
        late,
        data_bytes(DESCRIPTORS, descriptors),
    ];
    ordinals(0, &segments)
}

/// [PPC-Book3 p:29 s:4.2.6] Real addressing mode ignores EA bit 1, and with MSR\[HV\] = 0 and LPES1 = 1 the offset real mode mechanism controls the access.
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_absolute_branch_to_the_real_address_of_a_word_brings_its_written_r2_to_that_word() {
    assert_eq!(alias_site(&[li(4, 0)]), [(SC, Some(75))]);
    assert_eq!(alias_site(&[mask(), mfmsr(2), andc(2, 2, 3)]), [(SC, None)]);
}

/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
/// [PPC-Book1 p:15 s:1.12] A change from 64-bit mode to 32-bit mode sets the high-order 32 bits of the next instruction address to 0.
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_switches_to_32_bit_mode_out_of_the_code_can_enter_real_mode(
) {
    let msr_ir = li(4, i16::try_from(MSR_IR).expect("a low MSR bit"));
    assert_eq!(
        call_site(&[msr_ir, mtmsrd(4, false), PPC_BLR]),
        [(SC, None)]
    );
}

/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_rfids_to_a_held_word_keeps_the_mode() {
    let held = LEAF + 32;
    let mut leaf = kernel_address(held & 0xFFFF).to_vec();
    leaf.extend([
        mtspr(SPR_SRR0, 5),
        lis_sf(4),
        ori(4, MSR_IR),
        mtspr(SPR_SRR1, 4),
        RFID,
        PPC_BLR,
    ]);
    assert_eq!(leaf.len(), 9);
    assert_eq!(call_site(&leaf), [(SC, Some(75))]);
}
