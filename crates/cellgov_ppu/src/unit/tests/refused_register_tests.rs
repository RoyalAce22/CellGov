//! An access that a register word's model refuses stops as a refused
//! register access. An access to a word of the span that holds no
//! register word stays the unmodelled-storage stop.

use super::*;
use crate::exec::PpuFault;
use crate::fault_codes::{PpuFaultClass, FAULT_REFUSED_REGISTER};
use cellgov_exec::LocalDiagnostics;

#[test]
fn a_load_by_an_instruction_that_is_not_a_reader_is_refused() {
    // `li` runs at the reader's address, so `lwz` runs one word past it.
    // The first batch ends after `li`, so `lwz` runs in the second.
    let mem = memory(&[LI, LWZ], RegisterWord::known(WORD));
    let (first, mut unit, _) = run(&mem, 2, 0x5A);
    assert_eq!(stop(&first), (None, None, None));
    assert_eq!(unit.state().pc, SEGMENT + 4);
    let ctx = ExecutionContext::new(&mem);
    let r = unit.run_until_yield(Budget::new(1), &ctx, &mut Vec::new());
    assert_eq!(stop(&r), REFUSED_AT_WORD);
    assert_eq!(unit.state().gpr.as_array()[4], 0x5A);
    assert_eq!(unit.state().pc, SEGMENT + 4);
}

#[test]
fn a_load_of_a_span_word_with_no_register_word_stays_unmodelled() {
    // `lwz r4,4(r5)`: the word after the register word.
    let mem = memory(&[LWZ | 4], RegisterWord::known(WORD));
    let (r, _, _) = run(&mem, 1, 0x5A);
    let unheld = (
        Some(FaultKind::Guest(FAULT_UNMODELLED_STORAGE)),
        Some(PAGE_EA + OFFSET + 4),
        Some(SPAN + OFFSET + 4),
    );
    assert_eq!(stop(&r), unheld);
}

/// `std r4,0(r5)`.
const STD: u32 = (62 << 26) | (4 << 21) | (5 << 16);
/// `ld r4,0(r5)`.
const LD: u32 = (58 << 26) | (4 << 21) | (5 << 16);

#[test]
fn a_store_of_more_than_the_word_is_refused() {
    // The device's rule accepts a word of 0x5A, so only the width refuses.
    let mem = memory(&[STD], RegisterWord::UNKNOWN);
    let (r, _, effects) = run(&mem, 1, 0x5A);
    assert_eq!(stop(&r), REFUSED_AT_WORD);
    assert_eq!(writes(&effects), []);
}

#[test]
fn a_byte_store_past_the_first_byte_of_the_word_is_refused_at_that_byte() {
    // `stb r4,1(r5)`: the access starts one byte into the word, so the
    // word that holds it is found by rounding the address down.
    let mem = memory(&[STB | 1], RegisterWord::UNKNOWN);
    let (r, _, effects) = run(&mem, 1, 0x5A);
    let inside = (
        Some(FaultKind::Guest(FAULT_REFUSED_REGISTER)),
        Some(PAGE_EA + OFFSET + 1),
        Some(SPAN + OFFSET + 1),
    );
    assert_eq!(stop(&r), inside);
    assert_eq!(writes(&effects), []);
}

#[test]
fn a_readers_load_that_runs_past_its_word_stops_unmodelled_at_the_next_word() {
    // The word answers its first four bytes. The next four are a span
    // word with no register word.
    let mem = memory(&[LD], RegisterWord::known(WORD));
    let (r, unit, _) = run(&mem, 1, 0x5A);
    let unheld = (
        Some(FaultKind::Guest(FAULT_UNMODELLED_STORAGE)),
        Some(PAGE_EA + OFFSET + 4),
        Some(SPAN + OFFSET + 4),
    );
    assert_eq!(stop(&r), unheld);
    assert_eq!(unit.state().gpr.as_array()[4], 0x5A);
}

#[test]
fn a_refused_register_stop_is_a_cellgov_stop_of_the_unmodelled_class() {
    let fault = PpuFault::RefusedRegister {
        ea: PAGE_EA + OFFSET,
        ra: SPAN + OFFSET,
    };
    // The class half of the unmodelled stop with detail half 3.
    assert_eq!(FAULT_REFUSED_REGISTER, 0x0117_0003);
    assert_eq!(fault.guest_code(), FAULT_REFUSED_REGISTER);
    assert_eq!(fault.class(), PpuFaultClass::Unmodelled);
    assert_eq!(
        PpuFaultClass::of_code(FAULT_REFUSED_REGISTER),
        Some(PpuFaultClass::Unmodelled)
    );
    assert!(!fault.class().is_interrupt());
}

#[test]
fn a_refused_register_stop_fills_only_the_ea_and_the_real_address() {
    let fault = PpuFault::RefusedRegister {
        ea: PAGE_EA + OFFSET,
        ra: SPAN + OFFSET,
    };
    let mut diag = LocalDiagnostics::default();
    fault.annotate(SEGMENT, &mut diag);
    assert_eq!(diag.faulting_ea, Some(PAGE_EA + OFFSET));
    assert_eq!(diag.faulting_ra, Some(SPAN + OFFSET));
    assert_eq!(diag.interrupt, None);
    assert_eq!(diag.data_access, None);
}
