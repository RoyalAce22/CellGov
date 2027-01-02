//! Tests the effect of r2 writes on hypercall discovery.
//!
//! Facts: `hw.ppu_branch.or_medium_priority_hint`.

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

const TOC_IR: u64 = 0x1000 | MSR_IR;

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

/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book1 p:68 s:3.3.11] `andc` ANDs RS with the complement of RB and places the result into RA.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_an_msr_cleared_in_r2_in_a_function_puts_its_successor_in_real_mode() {
    // The TOC sets IR. Only the branch that skips the MSR read can bring the TOC to `mtmsrd`.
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

/// [PPC-Book3 p:23 s:3.4] `mfmsr` places the MSR into RT.
/// [PPC-Book3 p:22 s:3.4] `mtmsrd` with L = 0 sets MSR\[IR\] to RS\[IR\] | RS\[PR\].
#[test]
fn an_mtmsrd_of_the_msr_in_r2_in_a_function_keeps_the_mode() {
    // The fixture's TOC clears IR and PR, so using it in place of the saved MSR would change the mode.
    assert_eq!(TOC_REAL & (MSR_IR | MSR_PR), 0);
    let stub = [mfmsr(2), mtmsrd(2, false)];
    assert_eq!(function_site(&stub, TOC_REAL), [(SC, Some(75))]);
}

const TOC_KEEP: u64 = MSR_SF | 0x1000 | MSR_IR;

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

/// [PPC-Book3 p:71 s:5.5.9] An attempt to run an illegal instruction causes an Illegal Instruction type Program interrupt.
/// [PPC-Book3 p:62 s:5.4] An interrupt sets MSR bits IR and DR to 0.
/// [PPC-Book1 p:39 s:3.3.2] `ld` loads the doubleword at EA into RT.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
/// [PPC-Book1 p:25 s:2.4] `bcctr` reaches CTR0:61 || 0b00.
#[test]
fn a_real_mode_bctr_of_a_value_that_a_function_writes_into_r2_can_enter_a_named_real_address() {
    // The descriptor's TOC names no word. The value loaded from storage can name the window's `nop`.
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
