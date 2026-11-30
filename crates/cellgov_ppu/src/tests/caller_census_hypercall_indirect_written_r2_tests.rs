use super::hypercall_constant_join_tests::{bctr, descriptor, mtctr, DESCRIPTORS};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, pointers, word};
use super::hypercall_exit_toc_tests::translated_past;
use super::hypercall_real_mode_switch_tests::{mtmsrd, window, OUTSIDE, SC};
use super::hypercall_tests::li;
use super::hypercall_unfollowed_write_tests::mfmsr;
use super::hypercall_written_r2_tests::andc;
use super::*;
use cellgov_ps3_abi::hw::ppc_isa::PPC_BLR;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR};

/// A TOC with MSR\[IR\] at 1.
const TOC_IR: u64 = 0x1000 | MSR_IR;

/// The word that the data names and that only an indirect branch enters.
const ENTERED: u64 = OUTSIDE + 0x100;

/// The first word of a function that runs only `blr`.
const RETURNS: u64 = OUTSIDE + 0x200;

/// The window's site, with a function at [`OUTSIDE`] that runs `words`
/// and then `ld r9,0(r4); mtctr r9; bctr`. The word at [`ENTERED`] runs
/// `mtmsrd r2`, then branches to the path past the window's `blr`.
///
/// Descriptors with the TOC [`TOC_IR`] name [`OUTSIDE`] and
/// [`RETURNS`]. The `blr` at [`RETURNS`] brings that TOC to each word
/// that an indirect branch can enter.
fn entered_site(words: &[u32]) -> Vec<(u64, Option<u16>)> {
    let mut words = words.to_vec();
    words.extend([
        word(PpuInstruction::Ld {
            rt: 9,
            ra: 4,
            imm: 0,
        }),
        mtctr(9),
        bctr(),
    ]);
    let to_past = SC + 8;
    let at = ENTERED + 4;
    let entered = [
        mtmsrd(2, false),
        word(PpuInstruction::B {
            offset: i32::try_from(to_past.wrapping_sub(at).cast_signed()).expect("a near branch"),
            aa: false,
            link: false,
        }),
    ];
    let descriptors = [descriptor(OUTSIDE, TOC_IR), descriptor(RETURNS, TOC_IR)].concat();
    let segments = [
        code(OUTSIDE, &words),
        code(ENTERED, &entered),
        code(RETURNS, &[PPC_BLR]),
        window(76),
        translated_past(),
        pointers(&[ENTERED]),
        data_bytes(DESCRIPTORS, descriptors),
    ];
    ordinals(0, &segments)
}

/// The `bctr` runs after `mfmsr` gives r2 the MSR with MSR\[IR\] cleared,
/// so r2 holds that MSR at the entered word, and its `mtmsrd` puts its
/// successor in real mode. The TOC sets MSR\[IR\], and r2 does not hold
/// it.
///
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book1 p:68 s:3.3.11] `andc` ANDs RS with the complement of RB and places the result into RA.
/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_an_msr_cleared_in_r2_before_a_bctr_puts_the_entered_words_successor_in_real_mode() {
    let clear = i16::try_from(MSR_IR | MSR_DR).expect("low MSR bits");
    let built = [li(3, clear), mfmsr(2), andc(2, 2, 3)];
    assert_eq!(entered_site(&built), [(SC, None)]);
}

/// No word before the `bctr` writes r2, so r2 holds the TOC at the
/// entered word. The TOC sets MSR\[IR\], so the `mtmsrd` keeps the mode.
///
/// [OFW-4.93 lv2_kernel a:0x80000000002765e4-0x8000000000276600] A call through a descriptor loads LR from its first doubleword and r2 from its second.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_toc_in_r2_after_a_bctr_that_no_word_writes_r2_before_keeps_the_mode() {
    assert_eq!(entered_site(&[li(3, 0)]), [(SC, Some(75))]);
}
