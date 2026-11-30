//! The unit refuses a conditional store to a register word as a register
//! access. The reservation pair takes the alignment interrupt through a
//! caching-inhibited mapping and never reaches the word.

use super::*;
use cellgov_ps3_abi::hw::ppu_interrupt::VECTOR_ALIGNMENT;
use cellgov_sync::{ReservationTable, ReservedLine};

/// `lwarx r4,0,r5`.
const LWARX: u32 = (31 << 26) | (4 << 21) | (5 << 11) | (20 << 1);
/// `stwcx. r6,0,r5`.
const STWCX: u32 = (31 << 26) | (6 << 21) | (5 << 11) | (150 << 1) | 1;
/// PP = 2 with no caching-inhibited bit.
const PTE_CACHEABLE: u64 = 0b10;

/// The lines that `effects` reserves.
fn acquired(effects: &[Effect]) -> Vec<u64> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::ReservationAcquire { line_addr, .. } => Some(*line_addr),
            _ => None,
        })
        .collect()
}

#[test]
fn a_conditional_store_to_a_register_word_under_a_held_reservation_is_refused() {
    let mut mem = memory(&[LWARX, STWCX], RegisterWord::known(WORD));
    map_page(&mut mem, PAGE, SPAN, PTE_CACHEABLE);
    let (first, mut unit, reserve) = run(&mem, 2, 0x5A);
    assert_eq!(stop(&first), (None, None, None));
    assert_eq!(unit.state().gpr.as_array()[4], u64::from(WORD));
    assert_eq!(unit.state().pc, SEGMENT + 4);
    let line = ReservedLine::containing(SPAN + OFFSET);
    assert_eq!(acquired(&reserve), [line.addr()]);

    // The runtime commits the reservation before the next batch.
    let mut table = ReservationTable::new();
    table.insert_or_replace(UnitId::new(0), line);
    let ctx = ExecutionContext::new(&mem).with_reservations(&table);
    let mut effects = Vec::new();
    let r = unit.run_until_yield(Budget::new(1), &ctx, &mut effects);
    assert_eq!(stop(&r), REFUSED_AT_WORD);
    assert_eq!(writes(&effects), []);
    assert_eq!(unit.state().pc, SEGMENT + 4);
    assert_eq!(unit.state().reservation(), Some(line));
}

/// [PPC-Book3 p:70 s:5.5.8] An lwarx or stwcx. operand in caching-inhibited storage takes the alignment interrupt, and SRR0 holds the instruction's EA.
/// [CBE-Handbook p:253 s:9.5.8] The PPE takes that interrupt for a caching-inhibited lwarx or stwcx. operand whether or not a reservation is held.
#[test]
fn a_reservation_pair_on_an_inhibited_register_word_takes_the_alignment_interrupt() {
    for insn in [LWARX, STWCX] {
        let mem = memory(&[insn], RegisterWord::known(WORD));
        let (r, unit, effects) = run(&mem, 1, 0x5A);
        let record = r.local_diagnostics.interrupt.unwrap();
        assert_eq!(stop(&r).0, None);
        assert_eq!((record.vector, record.srr0), (VECTOR_ALIGNMENT, SEGMENT));
        assert_eq!(writes(&effects), []);
        assert_eq!(acquired(&effects), [0u64; 0]);
        assert_eq!(unit.state().reservation(), None);
    }
}
