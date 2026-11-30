use super::hypercall_constant_join_tests::{descriptor, mtctr, DESCRIPTORS};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, word};
use super::hypercall_exit_toc_tests::{lv1_returns, translated_past};
use super::hypercall_real_mode_switch_tests::{
    lis_sf, mtmsrd, mtspr, ori, shift_left, window, OUTSIDE, RFID, SC,
};
use super::hypercall_tests::li;
use super::hypercall_unfollowed_write_tests::mfmsr;
use super::hypercall_written_r2_tests::andc;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_SF, SPR_SRR0, SPR_SRR1};

/// A TOC with MSR\[SF\] and MSR\[IR\] at 1, so an `mtmsrd` of it keeps
/// the mode.
const TOC_IR: u64 = MSR_SF | 0x1000 | MSR_IR;

/// The first word of the routine that the function calls.
const LEAF: u64 = OUTSIDE + 0x200;

/// The word that only the function's `rfid` enters.
const ENTERED: u64 = OUTSIDE + 0x100;

/// The first word of a function that runs only `blr`.
const RETURNS: u64 = OUTSIDE + 0x300;

/// An address that no segment holds.
const NOWHERE: u64 = OUTSIDE + 0x10_0000;

/// `li r3,MSR_IR|MSR_DR`, the mask of the bits that `andc` clears.
fn mask() -> u32 {
    li(3, i16::try_from(MSR_IR | MSR_DR).expect("low MSR bits"))
}

/// `mfmsr r2; andc r2,r2,r3`, which leaves in r2 the MSR with the bits of
/// r3 cleared.
fn cleared_msr() -> [u32; 2] {
    [mfmsr(2), andc(2, 2, 3)]
}

/// A branch at `from` to `to`, which links when `link` is set.
fn branch(from: u64, to: u64, link: bool) -> u32 {
    word(PpuInstruction::B {
        offset: i32::try_from(to.wrapping_sub(from).cast_signed()).expect("a near branch"),
        aa: false,
        link,
    })
}

/// `mtmsrd r2` at `at`, then a branch to the path past the window's
/// `blr`.
fn switch_then_past(at: u64) -> [u32; 2] {
    [mtmsrd(2, false), branch(at + 4, SC + 8, false)]
}

/// The window's site, with a function at [`OUTSIDE`] that runs
/// `li r3,MSR_IR|MSR_DR; bl to; mtmsrd r2` and then branches to the path
/// past the window's `blr`. The routine at [`LEAF`] runs `leaf`.
///
/// A descriptor with the TOC [`TOC_IR`] names [`OUTSIDE`].
fn call_site(to: u64, leaf: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut words = vec![mask(), branch(OUTSIDE + 4, to, true)];
    words.extend(switch_then_past(OUTSIDE + 8));
    let [early, late] = lv1_returns();
    let segments = [
        code(OUTSIDE, &words),
        code(LEAF, leaf),
        window(76),
        translated_past(),
        early,
        late,
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, TOC_IR)),
    ];
    ordinals(0, &segments)
}

/// The routine writes the MSR with MSR\[IR\] cleared into r2 and returns,
/// so r2 holds that MSR at the return point, and its `mtmsrd` puts its
/// successor in real mode. The TOC sets MSR\[IR\], and r2 does not hold
/// it.
///
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book1 p:68 s:3.3.11] `andc` ANDs RS with the complement of RB and places the result into RA.
/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_a_routine_that_writes_r2_puts_its_successor_in_real_mode() {
    let leaf = [cleared_msr()[0], cleared_msr()[1], PPC_BLR];
    assert_eq!(call_site(LEAF, &leaf), [(SC, None)]);
}

/// The routine does not write r2, so r2 holds the TOC at the return
/// point. The TOC sets MSR\[IR\], so the `mtmsrd` keeps the mode.
///
/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_toc_in_r2_after_a_call_to_a_routine_that_keeps_r2_keeps_the_mode() {
    assert_eq!(call_site(LEAF, &[li(4, 0), PPC_BLR]), [(SC, Some(75))]);
}

/// No segment holds the routine, so it can leave any value in r2, and
/// the `mtmsrd` can put its successor in real mode.
///
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_to_an_address_outside_the_code_puts_its_successor_in_real_mode() {
    assert_eq!(call_site(NOWHERE, &[PPC_BLR]), [(SC, None)]);
}

/// `li r5,1; rldicr r5,r5,63,0; ori r5,r5,low`, which builds the kernel
/// address with the low bits `low`.
fn kernel_address(low: u64) -> [u32; 3] {
    [li(5, 1), shift_left(5, 63), ori(5, low)]
}

/// The window's site, with a function at [`OUTSIDE`] that runs `words`
/// and then an `rfid` to [`ENTERED`] with MSR\[SF\] and MSR\[IR\] at 1 in
/// SRR1. The word at [`ENTERED`] runs `mtmsrd r2`, then branches to the
/// path past the window's `blr`.
///
/// Descriptors with the TOC [`TOC_IR`] name [`OUTSIDE`] and
/// [`RETURNS`]. The `blr` at [`RETURNS`] brings that TOC to each word
/// that an indirect branch can enter.
fn rfid_site(words: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut words = words.to_vec();
    words.extend(kernel_address(ENTERED & 0xFFFF));
    words.extend([
        mtspr(SPR_SRR0, 5),
        lis_sf(4),
        ori(4, MSR_IR),
        mtspr(SPR_SRR1, 4),
        RFID,
    ]);
    let descriptors = [descriptor(OUTSIDE, TOC_IR), descriptor(RETURNS, TOC_IR)].concat();
    let [early, late] = lv1_returns();
    let segments = [
        code(OUTSIDE, &words),
        code(ENTERED, &switch_then_past(ENTERED)),
        code(RETURNS, &[PPC_BLR]),
        window(76),
        translated_past(),
        early,
        late,
        data_bytes(DESCRIPTORS, descriptors),
    ];
    ordinals(0, &segments)
}

/// The `rfid` runs after `mfmsr` gives r2 the MSR with MSR\[IR\] cleared,
/// so r2 holds that MSR at the entered word, and its `mtmsrd` puts its
/// successor in real mode.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_an_msr_cleared_in_r2_before_an_rfid_puts_the_entered_words_successor_in_real_mode()
{
    let built = [mask(), cleared_msr()[0], cleared_msr()[1]];
    assert_eq!(rfid_site(&built), [(SC, None)]);
}

/// No word before the `rfid` writes r2, so r2 holds the TOC at the
/// entered word, and the `mtmsrd` keeps the mode.
///
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_toc_in_r2_after_an_rfid_that_no_word_writes_r2_before_keeps_the_mode() {
    assert_eq!(rfid_site(&[mask()]), [(SC, Some(75))]);
}

/// A kernel address that no segment holds, which [`kernel_address`]
/// builds from its low 16 bits.
const UNHELD: u64 = OUTSIDE + 0x2000;

/// The window's site, with a function at [`OUTSIDE`] that runs
/// `li r3,MSR_IR|MSR_DR`, builds [`UNHELD`] in r5, copies r5 into a
/// branch register with `copy`, calls through it with `call`, runs
/// `mtmsrd r2` and then branches to the path past the window's `blr`.
///
/// A descriptor with the TOC [`TOC_IR`] names [`OUTSIDE`].
fn register_call_site(copy: u32, call: u32) -> Vec<(u64, Option<u16>)> {
    let mut words = vec![mask()];
    words.extend(kernel_address(UNHELD & 0xFFFF));
    words.extend([copy, call]);
    words.extend(switch_then_past(OUTSIDE + 24));
    let segments = [
        code(OUTSIDE, &words),
        window(76),
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, TOC_IR)),
    ];
    ordinals(0, &segments)
}

/// No segment holds the routine that the `bcctrl` or the `bclrl` calls,
/// so it can leave any value in r2, and the `mtmsrd` can put its
/// successor in real mode.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_r2_after_a_call_through_ctr_or_lr_outside_the_code_can_enter_real_mode() {
    let bcctrl = word(PpuInstruction::Bcctr {
        bo: 0b10100,
        bi: 0,
        link: true,
    });
    let bclrl = word(PpuInstruction::Bclr {
        bo: 0b10100,
        bi: 0,
        link: true,
    });
    let mtlr = word(PpuInstruction::Mtlr { rs: 5 });
    assert_eq!(register_call_site(mtctr(5), bcctrl), [(SC, None)]);
    assert_eq!(register_call_site(mtlr, bclrl), [(SC, None)]);
}
