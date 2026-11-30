use super::hypercall_constant_join_tests::{
    bctr, descriptor, mtctr, skip, DESCRIPTORS, NOWHERE, WINDOW_RESOLVED,
};
use super::hypercall_ctr_decrement_tests::{quiet, QUIET_SC, VECTOR};
use super::hypercall_entry_tests::{code, data_bytes, ordinals, pointers, word};
use super::hypercall_exit_toc_tests::translated_past;
use super::hypercall_real_mode_switch_tests::{mtmsrd, window, OUTSIDE, SC};
use super::hypercall_tests::li;
use super::hypercall_unfollowed_write_tests::mfmsr;
use super::*;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_PR, MSR_SF};

/// A TOC with MSR\[IR\] at 1.
const TOC_IR: u64 = 0x1000 | MSR_IR;

/// A TOC with MSR\[IR\] and MSR\[PR\] at 0.
const TOC_REAL: u64 = 0x9000;

/// The window's site, with a stub at [`OUTSIDE`] that a descriptor with
/// the TOC `toc` names. The stub runs `words`, then branches to the path
/// past the window's `blr`.
fn function_site(words: &[u32], toc: u64) -> Vec<(u64, Option<u16>)> {
    let mut words = words.to_vec();
    let at = OUTSIDE + 4 * words.len() as u64;
    let to_past = SC + 8;
    words.push(word(PpuInstruction::B {
        offset: i32::try_from(to_past.wrapping_sub(at).cast_signed()).expect("a near branch"),
        aa: false,
        link: false,
    }));
    let segments = [
        code(OUTSIDE, &words),
        window(76),
        translated_past(),
        pointers(&[OUTSIDE]),
        data_bytes(DESCRIPTORS, descriptor(OUTSIDE, toc)),
    ];
    ordinals(0, &segments)
}

/// `andc ra,rs,rb`.
pub(super) fn andc(ra: u8, rs: u8, rb: u8) -> u32 {
    word(PpuInstruction::Andc {
        ra,
        rs,
        rb,
        rc: false,
    })
}

/// The MSR that `mfmsr` gives r2 has MSR\[IR\] cleared, so the `mtmsrd`
/// puts its successor in real mode. The TOC sets MSR\[IR\], and r2 does
/// not hold it. The second stub puts a join before the `mtmsrd`. In the
/// third stub, a `blt` past the `mfmsr` brings the TOC to the `mtmsrd`
/// beside the cleared MSR.
///
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book1 p:68 s:3.3.11] `andc` ANDs RS with the complement of RB and places the result into RA.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_an_msr_cleared_in_r2_in_a_function_puts_its_successor_in_real_mode() {
    let clear = i16::try_from(MSR_IR | MSR_DR).expect("low MSR bits");
    let built = [li(3, clear), mfmsr(2), andc(2, 2, 3)];
    let stubs = [
        [built.as_slice(), &[mtmsrd(2, false)]].concat(),
        [built.as_slice(), &[skip(0), mtmsrd(2, false)]].concat(),
        vec![
            li(3, clear),
            skip(2),
            mfmsr(2),
            andc(2, 2, 3),
            mtmsrd(2, false),
        ],
    ];
    assert_eq!(stubs.len(), 3);
    for stub in stubs {
        assert_eq!(function_site(&stub, TOC_IR), [(SC, None)], "{stub:08x?}");
    }
}

/// The `mtmsrd` writes back the MSR that `mfmsr` gives r2, so it keeps
/// the mode. The TOC clears MSR\[IR\] and MSR\[PR\], and r2 does not hold
/// it.
///
/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_msr_in_r2_in_a_function_keeps_the_mode() {
    assert_eq!(TOC_REAL & (MSR_IR | MSR_PR), 0);
    let stub = [mfmsr(2), mtmsrd(2, false)];
    assert_eq!(function_site(&stub, TOC_REAL), [(SC, Some(75))]);
}

/// A TOC with MSR\[SF\] and MSR\[IR\] at 1 and MSR\[PR\] at 0.
const TOC_KEEP: u64 = MSR_SF | 0x1000 | MSR_IR;

/// `or r2,r2,r2` leaves r2 as it was, so r2 still holds the TOC after it.
/// The TOC keeps MSR\[SF\] and MSR\[IR\] at 1, so the `mtmsrd` keeps the
/// mode. A `blt` past the `or` makes the `mtmsrd` a join, where the scan
/// keeps no constant of the paths.
///
/// [PPC-Book1 p:65 s:3.3.11] `or Rx,Rx,Rx` with Rx = 2 is the hint for medium priority.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\] and MSR\[SF\] to RS bit 0 | RS bit 1.
#[test]
fn an_mtmsrd_of_r2_after_the_medium_priority_hint_in_a_function_keeps_the_mode() {
    assert_eq!(TOC_KEEP & MSR_PR, 0);
    let hint = word(PpuInstruction::Or {
        ra: 2,
        rs: 2,
        rb: 2,
        rc: false,
    });
    let stub = [skip(1), hint, mtmsrd(2, false)];
    assert_eq!(function_site(&stub, TOC_KEEP), [(SC, Some(75))]);
}

/// The real address of the window's `nop`, after its `li r11`.
const NOP_REAL: u64 = 0x3004;

/// The ordinals with `words` at [`VECTOR`], which a descriptor with the
/// TOC [`NOWHERE`] names, the window, the second window, and a value in
/// the data that is the real address of the window's `nop`.
fn vector_function_sites(words: &[u32]) -> Vec<(u64, Option<u16>)> {
    let segments = [
        code(VECTOR, words),
        super::hypercall_ctr_decrement_tests::looping_window(),
        quiet(),
        pointers(&[NOP_REAL]),
        data_bytes(DESCRIPTORS, descriptor(VECTOR, u64::from(NOWHERE))),
    ];
    ordinals(0, &segments)
}

/// The `ld` gives r2 a value from storage, so the `bctr` in real mode
/// can enter the word at any real address that the data names. The
/// window's `nop` is such a word, and r11 is unset there. With r2 at the
/// TOC, the `bctr` goes only to a word that no segment holds. The second
/// case puts a join after the `ld`. The third case has a word that does
/// not decode in place of the `ld`: the handler that emulates it can
/// write r2.
///
/// [PPC-Book3 p:71 s:5.5.9] An attempt to run an illegal instruction causes an Illegal Instruction type Program interrupt.
/// [PPC-Book3 p:62 s:5.4] An interrupt sets MSR bits IR and DR to 0.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_real_mode_bctr_of_a_value_that_a_function_writes_into_r2_can_enter_a_named_real_address() {
    let load = word(PpuInstruction::Ld {
        rt: 2,
        ra: 3,
        imm: 0,
    });
    let copy = word(PpuInstruction::Or {
        ra: 9,
        rs: 2,
        rb: 2,
        rc: false,
    });
    let tail = [copy, mtctr(9), bctr()];
    assert_eq!(vector_function_sites(&tail), WINDOW_RESOLVED);
    let undecoded = 0;
    assert!(crate::decode::decode(undecoded).is_err());
    let cases = [
        [[load].as_slice(), &tail].concat(),
        [[load, skip(0)].as_slice(), &tail].concat(),
        [[undecoded].as_slice(), &tail].concat(),
    ];
    assert_eq!(cases.len(), 3);
    for words in cases {
        let sites = vector_function_sites(&words);
        assert_eq!(sites, [(SC, None), (QUIET_SC, Some(77))], "{words:08x?}");
    }
}
