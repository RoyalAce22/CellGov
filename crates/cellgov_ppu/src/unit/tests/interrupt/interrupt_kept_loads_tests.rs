//! An `lmw`, `lswi` or `lswx` keeps the GPRs it loads before its fault,
//! and publishes their reads, at every budget and wherever its batch
//! starts. The observation of the step reports the same state.
//!
//! [CBE-Handbook p:254 s:9.5.9] For an invalid form whose RA is in the range, the PPE completes the loads up to the collision and takes the interrupt there.
//! Facts: `topic:hw.ppu_load_store.loads_before_fault`.

use super::interrupt_support::*;
use crate::fault_codes::FAULT_CHECKSTOP;
use crate::observation::{
    finish_observation, PpuArchitecturalState, PpuObservationInput, PpuObservedOutcome,
};
use crate::store_buffer::StoreBuffer;
use crate::PpuExecutionUnit;
use cellgov_effects::{Effect, FaultKind};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{GuestMemory, PageSize, Region, RegionAccess};
use cellgov_ps3_abi::hw::ppu_interrupt as irq;
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_I, SLB_KS};
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_DR;

/// `lmw r29, 0(r30)`: RA = r30 is the second register of the range.
const LMW_R29_R30: u32 = (46 << 26) | (29 << 21) | (30 << 16);

/// `lswi r29, r30, 8`: it loads r29 and r30, and RA = r30 is the second.
const LSWI_R29_R30_8: u32 = (31 << 26) | (29 << 21) | (30 << 16) | (8 << 11) | (597 << 1);

/// `lswx r29, r30, r28` with the XER byte count 8. It loads as
/// [`LSWI_R29_R30_8`] does, from r30 + r28.
const LSWX_R29_R30_R28: u32 = (31 << 26) | (29 << 21) | (30 << 16) | (28 << 11) | (533 << 1);

/// The word at [`DATA`], which r29 takes.
const WORD: u32 = 0x1234_5678;

/// The fault of a step that ends at CellGov's checkstop.
const CHECKSTOP: Option<FaultKind> = Some(FaultKind::Guest(FAULT_CHECKSTOP));

/// r28 to r31 before the load, and the XER byte count of the `lswx`.
const R28: u64 = 0;
const R29: u64 = 0xA9A9;
const R30: u64 = DATA;
const R31: u64 = 0xB1B1;
const XER: u64 = 8;

/// The read of the word that r29 takes: an `lmw` reads it whole, and a load
/// string reads it a byte at a time.
const WORD_READ: &[(u64, u64)] = &[(DATA, 4)];
const BYTE_READS: &[(u64, u64)] = &[(DATA, 1), (DATA + 1, 1), (DATA + 2, 1), (DATA + 3, 1)];

/// (code, budget, MSR, reads). An MSR of `None` is a thread with no
/// supervisor registers.
type Case<'a> = (&'a [u32], u64, Option<u64>, &'a [(u64, u64)]);

/// The reads that `effects` carries in the 8 bytes from `DATA`, as (address,
/// length).
fn data_reads(effects: &[Effect]) -> Vec<(u64, u64)> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::SharedReadIntent { range, .. } => Some((range.start().raw(), range.length())),
            _ => None,
        })
        .filter(|&(at, _)| (DATA..DATA + 8).contains(&at))
        .collect()
}

/// Runs `code` on `unit` from [`CODE`] in batches of `budget` until a
/// batch ends other than on the budget. Returns that batch's yield reason,
/// its effects and the state its observation reports.
fn run_to_fault(
    unit: &mut PpuExecutionUnit,
    code: &[u32],
    budget: u64,
) -> (YieldReason, Vec<Effect>, PpuArchitecturalState) {
    let mut mem = memory(code);
    put_words(&mut mem, DATA, &[WORD]);
    unit.state_mut().set_gpr(28, R28);
    unit.state_mut().set_gpr(29, R29);
    unit.state_mut().set_gpr(30, R30);
    unit.state_mut().set_gpr(31, R31);
    unit.state_mut().set_xer(XER);
    for _ in 0..4 {
        let entry = unit.state().clone();
        let (r, effects) = run(unit, &mem, budget);
        let reason = r.yield_reason;
        if reason != YieldReason::BudgetExhausted {
            let observation = finish_observation(PpuObservationInput {
                initial_state: &entry,
                final_state: unit.state(),
                memory_base: DATA,
                initial_memory: &[],
                outcome: PpuObservedOutcome::RuntimeStep(Box::new(r)),
                effects: effects.clone(),
                stores: StoreBuffer::new(),
                unit: UnitId::new(0),
            })
            .expect("the step stores nothing");
            return (reason, effects, observation.state);
        }
        // The load runs again in the next batch, so this one commits none of it.
        assert_eq!(unit.state().gpr[29], R29, "{code:08x?}, budget {budget}");
    }
    panic!("no fault in 4 batches");
}

#[test]
fn an_invalid_lmw_or_load_string_keeps_its_loaded_registers_at_every_budget_and_batch_position() {
    let first = [LMW_R29_R30];
    let second = [NOP, LMW_R29_R30];
    let lswi = [LSWI_R29_R30_8];
    let lswx = [LSWX_R29_R30_R28];
    let second_lswi = [NOP, LSWI_R29_R30_8];
    let second_lswx = [NOP, LSWX_R29_R30_R28];
    let cases: [Case<'_>; 18] = [
        (&first, 1, Some(KERNEL_MSR), WORD_READ),
        (&first, 8, Some(KERNEL_MSR), WORD_READ),
        (&second, 8, Some(KERNEL_MSR), WORD_READ),
        (&first, 1, None, WORD_READ),
        (&first, 8, None, WORD_READ),
        (&second, 8, None, WORD_READ),
        (&lswi, 1, Some(KERNEL_MSR), BYTE_READS),
        (&lswi, 8, Some(KERNEL_MSR), BYTE_READS),
        (&second_lswi, 8, Some(KERNEL_MSR), BYTE_READS),
        (&lswi, 1, None, BYTE_READS),
        (&lswi, 8, None, BYTE_READS),
        (&second_lswi, 8, None, BYTE_READS),
        (&lswx, 1, Some(KERNEL_MSR), BYTE_READS),
        (&lswx, 8, Some(KERNEL_MSR), BYTE_READS),
        (&second_lswx, 8, Some(KERNEL_MSR), BYTE_READS),
        (&lswx, 1, None, BYTE_READS),
        (&lswx, 8, None, BYTE_READS),
        (&second_lswx, 8, None, BYTE_READS),
    ];
    for (code, budget, msr, reads) in cases {
        let mut unit = match msr {
            Some(msr) => kernel_unit(msr),
            None => {
                let mut unit = PpuExecutionUnit::new(UnitId::new(0));
                unit.state_mut().pc = CODE;
                unit
            }
        };
        let label = format!("{code:08x?}, budget {budget}, msr {msr:?}");
        let (reason, effects, observed) = run_to_fault(&mut unit, code, budget);
        if msr.is_some() {
            assert_eq!(reason, YieldReason::InterruptBoundary, "{label}");
            assert_eq!(unit.state().pc, irq::VECTOR_PROGRAM, "{label}");
        } else {
            assert_eq!(reason, YieldReason::Fault, "{label}");
            assert_eq!(unit.status(), UnitStatus::Faulted, "{label}");
        }
        let gpr = &unit.state().gpr;
        assert_eq!(
            (gpr[29], gpr[30], gpr[31]),
            (u64::from(WORD), R30, R31),
            "{label}"
        );
        assert_eq!(
            observed,
            PpuArchitecturalState::capture(unit.state()),
            "{label}"
        );
        assert_eq!(data_reads(&effects), reads, "{label}");
    }
}

/// `lmw r28, 0(r30)`: invalid, with r28 and r29 ahead of the collision.
const LMW_R28_R30: u32 = (46 << 26) | (28 << 21) | (30 << 16);
/// `lmw r28, 0(r5)`: valid.
const LMW_R28_R5: u32 = (46 << 26) | (28 << 21) | (5 << 16);
/// `lswi r28, r5, 16`: valid.
const LSWI_R28_R5_16: u32 = (31 << 26) | (28 << 21) | (5 << 16) | (16 << 11) | (597 << 1);

/// The last word of a page: r28 takes it, and the word for r29 lies in the
/// next page.
const LAST_WORD_EA: u64 = SEGMENT + 0xFFC;
/// The real address of the page that holds [`LAST_WORD_EA`], and of the
/// page after it.
const PAGE_RA: u64 = 0x5_0000;
const NEXT_RA: u64 = 0x6_0000;
/// The real address of a page past the end of memory, which no storage
/// holds.
const NO_STORAGE_RA: u64 = MEMORY as u64;
/// Page protection that lets a supervisor thread read and write.
const READ_WRITE: u64 = 0b10;

/// Returns a thread that translates data accesses and not instruction
/// fetches, and a memory that holds:
///
/// - `code`;
/// - the page of [`LAST_WORD_EA`], mapped to [`PAGE_RA`], with [`WORD`] as
///   its last word;
/// - the next page, mapped to `next` (a real address with its storage control
///   bits), or not mapped.
fn at_page_end(code: &[u32], next: Option<u64>) -> (PpuExecutionUnit, GuestMemory) {
    let mut mem = memory(code);
    put_words(&mut mem, PAGE_RA + 0xFFC, &[WORD]);
    map_pages(&mut mem, PAGE_RA, next);
    (page_end_unit(), mem)
}

/// Maps the page of [`LAST_WORD_EA`] to `first`, and the page after it to
/// `next` when there is one.
fn map_pages(mem: &mut GuestMemory, first: u64, next: Option<u64>) {
    map_page(mem, 0, first, READ_WRITE);
    if let Some(next) = next {
        map_page(mem, 1, next, READ_WRITE);
    }
}

/// A thread at [`CODE`] that translates data and not fetches, with
/// [`LAST_WORD_EA`] in r5 and r30.
fn page_end_unit() -> PpuExecutionUnit {
    let mut unit = kernel_unit(KERNEL_MSR | MSR_DR);
    let state = unit.state_mut();
    state.set_gpr(5, LAST_WORD_EA);
    state.set_gpr(28, R28);
    state.set_gpr(29, R29);
    state.set_gpr(30, LAST_WORD_EA);
    unit
}

#[test]
fn a_load_that_faults_at_the_next_page_keeps_the_register_before_it_in_every_batch() {
    // `lwz r6, 0(r5)` puts the first page in the translation cache.
    let warm = lwz(6, 0, 5);
    // (the next page, the vector).
    // [CBE-Handbook p:253 s:9.5.8] An lmw or load string operand in caching-inhibited storage takes the alignment interrupt.
    for (next, vector) in [
        (None, irq::VECTOR_DATA_STORAGE),
        (Some(NEXT_RA | PTE_I), irq::VECTOR_ALIGNMENT),
        (Some(NO_STORAGE_RA | PTE_I), irq::VECTOR_ALIGNMENT),
    ] {
        for load in [LMW_R28_R30, LMW_R28_R5, LSWI_R28_R5_16] {
            for (code, budget) in [
                (&[load][..], 1),
                (&[load], 8),
                (&[NOP, load], 8),
                (&[warm, load], 1),
                (&[warm, load], 8),
            ] {
                let label = format!("{code:08x?}, budget {budget}, next page {next:x?}");
                let (mut unit, mem) = at_page_end(code, next);
                let effects = loop {
                    let (r, effects) = run(&mut unit, &mem, budget);
                    if r.yield_reason == YieldReason::InterruptBoundary {
                        break effects;
                    }
                    assert_eq!(r.yield_reason, YieldReason::BudgetExhausted, "{label}");
                    // The load runs again in the next batch, so this one
                    // commits none of it.
                    assert_eq!(unit.state().gpr[28], R28, "{label}");
                };
                let state = unit.state();
                assert_eq!(state.pc, vector, "{label}");
                assert_eq!(
                    (state.gpr[28], state.gpr[29]),
                    (u64::from(WORD), R29),
                    "{label}"
                );
                let sup = state.supervisor().expect("a kernel thread");
                assert_eq!(sup.dar, LAST_WORD_EA + 4, "{label}");
                let last_word = PAGE_RA + 0xFFC;
                let read = effects.iter().any(|e| {
                    matches!(e, Effect::SharedReadIntent { range, .. }
                        if range.start().raw() == last_word)
                });
                assert!(read, "{label}: the read of r28's word");
            }
        }
    }
}

#[test]
fn a_load_that_the_next_page_refuses_logs_its_reserved_read_once() {
    // The page of the last word is reserved-zero storage, which logs each
    // read.
    const RESERVED_RA: u64 = 0x50_0000;
    for next in [None, Some(NEXT_RA | PTE_I), Some(NO_STORAGE_RA | PTE_I)] {
        let mut mem = GuestMemory::from_regions(vec![
            Region::new(0, MEMORY, "flat", PageSize::Page4K),
            Region::with_access(
                RESERVED_RA,
                0x1000,
                "reserved",
                PageSize::Page4K,
                RegionAccess::ReservedZeroReadable,
            ),
        ])
        .expect("two disjoint regions");
        put_words(&mut mem, CODE, &[LMW_R28_R5]);
        map_pages(&mut mem, RESERVED_RA, next);
        let (r, _) = run(&mut page_end_unit(), &mem, 1);
        assert_eq!(r.yield_reason, YieldReason::InterruptBoundary, "{next:x?}");
        assert_eq!(mem.provisional_read_count(), 1, "{next:x?}");
    }
}

#[test]
fn a_load_between_an_inhibited_page_and_a_page_that_refuses_it_stops_at_its_first_word() {
    // Each load starts at the last word of the first page.
    const READ_WRITE_INHIBITED: u64 = NEXT_RA | PTE_I | READ_WRITE;
    const NO_STORAGE: u64 = NO_STORAGE_RA | READ_WRITE;
    /// [PPC-Book3 p:45 s:4.10.1] With key 1, PP 00 permits no access and PP 10 permits reads and writes.
    const NO_ACCESS: u64 = PAGE_RA;
    // (doubleword 1 of the first page's entry and of the next page's, the
    // vector, or `None` for a stop that no interrupt delivers).
    // [CBE-Handbook p:290 s:9.10] A fixed-point load's alignment interrupt in caching-inhibited storage precedes the page-protection data storage interrupt.
    // Facts: `topic:hw.ppu_load_store.loads_before_fault`.
    for (first, next, vector) in [
        (
            NO_ACCESS,
            READ_WRITE_INHIBITED,
            Some(irq::VECTOR_DATA_STORAGE),
        ),
        (READ_WRITE_INHIBITED, NO_ACCESS, Some(irq::VECTOR_ALIGNMENT)),
        (
            READ_WRITE_INHIBITED,
            NO_STORAGE,
            Some(irq::VECTOR_ALIGNMENT),
        ),
        // [CBE-Handbook p:247 s:9.5.2] The one source of a machine check is a data error on a caching-inhibited load, such as a load from a nonexistent address.
        // [PPC-Book3 p:66 s:5.5.2] An access to nonexistent storage may enter the checkstop state.
        // The first page is cacheable, so its load takes no machine check, and CellGov stops at the checkstop.
        (NO_STORAGE, READ_WRITE_INHIBITED, None),
    ] {
        for load in [LMW_R28_R30, LMW_R28_R5, LSWI_R28_R5_16] {
            let label = format!("{load:08x}, pages {first:x} and {next:x}");
            let mut mem = memory(&[load]);
            map_page(&mut mem, 0, first, 0);
            map_page(&mut mem, 1, next, 0);
            let mut unit = page_end_unit();
            let mut supervisor = sup(&unit).clone();
            supervisor.slb[0].vsid_flags |= SLB_KS;
            unit.state_mut().set_supervisor(Some(supervisor));
            let (r, _) = run(&mut unit, &mem, 1);
            match vector {
                Some(vector) => {
                    assert_eq!(r.yield_reason, YieldReason::InterruptBoundary, "{label}");
                    assert_eq!(unit.state().pc, vector, "{label}");
                    assert_eq!(sup(&unit).dar, LAST_WORD_EA, "{label}");
                }
                None => {
                    assert_eq!(r.yield_reason, YieldReason::Fault, "{label}");
                    assert_eq!(r.fault, CHECKSTOP, "{label}");
                }
            }
            assert_eq!(unit.state().gpr[28], R28, "{label}");
        }
    }
}

#[test]
fn a_load_that_no_storage_answers_stops_ahead_of_an_inhibited_region_in_its_own_page() {
    // No storage holds the first half of this cacheable page, and a
    // caching-inhibited region holds the second half.
    // Facts: `topic:hw.ppu_load_store.loads_before_fault`.
    const SPLIT_RA: u64 = 0x50_0000;
    for load in [LMW_R28_R5, LSWI_R28_R5_16] {
        let mut mem = GuestMemory::from_regions(vec![
            Region::new(0, MEMORY, "flat", PageSize::Page4K),
            Region::new(SPLIT_RA + 0x800, 0x800, "inhibited", PageSize::Page4K)
                .with_caching_inhibited(),
        ])
        .expect("two disjoint regions");
        put_words(&mut mem, CODE, &[load]);
        map_pages(&mut mem, SPLIT_RA, None);
        let mut unit = page_end_unit();
        unit.state_mut().set_gpr(5, SEGMENT + 0x7FC);
        let (r, _) = run(&mut unit, &mem, 1);
        assert_eq!(r.yield_reason, YieldReason::Fault, "{load:08x}");
        // [PPC-Book3 p:66 s:5.5.2] An access to nonexistent storage may enter the checkstop state.
        assert_eq!(r.fault, CHECKSTOP, "{load:08x}");
        assert_eq!(unit.state().gpr[28], R28, "{load:08x}");
    }
}

#[test]
fn a_batch_that_ends_at_a_translation_miss_commits_no_register_of_the_load() {
    // `stw r6, -0xFFC(r5)` writes the first word of the first page, and the
    // next page maps the same real page. The buffered store holds back the
    // translation of that page, so the batch ends at the load.
    let store = stw(6, 0xF004, 5);
    let (mut unit, mem) = at_page_end(&[store, LMW_R28_R5], Some(PAGE_RA));
    let (r, _) = run(&mut unit, &mem, 8);
    assert_eq!(r.yield_reason, YieldReason::BudgetExhausted);
    assert_eq!(
        unit.state().pc,
        CODE + 4,
        "the batch ends ahead of the load"
    );
    assert_eq!((unit.state().gpr[28], unit.state().gpr[29]), (R28, R29));
    let (_, _) = run(&mut unit, &mem, 1);
    assert_eq!(unit.state().pc, CODE + 8);
    assert_eq!(unit.state().gpr[28], u64::from(WORD));
}
