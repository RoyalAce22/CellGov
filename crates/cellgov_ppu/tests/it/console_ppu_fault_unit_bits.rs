//! Replays `ppu_fault_unit_bits` on a thread without supervisor registers,
//! and its invalid update forms also on a thread with them. The 4.93 capture
//! supplies the saved MSR of a thread that a data storage, an alignment or an
//! illegal-instruction interrupt stopped.

use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize};
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::{PpuExecutionUnit, PpuFaultClass};
use cellgov_ps3_abi::hw::ppu_interrupt::{SRR1_PROGRAM_ILLEGAL, VECTOR_PROGRAM};
use cellgov_ps3_abi::hw::ppu_supervisor::{GAME_THREAD_MSR, MSR_DR, MSR_FP, MSR_IR};
use cellgov_time::Budget;

const PROBE: &str = "ppu_fault_unit_bits";

/// The case count of the probe.
const CASES: usize = 23;
/// The words ahead of the first case, and those of one case.
const HEADER_WORDS: usize = 8;
const CASE_WORDS: usize = 14;

/// The event data that the 4.93 kernel gives each interrupt.
const EVENT_ILLEGAL: u64 = 0x0400_0000;
const EVENT_DATA_STORAGE: u64 = 0x2000_0000;
const EVENT_ALIGNMENT: u64 = 0x2_0000_0000;

/// The start of RSX local memory.
const LOCAL: u64 = 0xC000_0000;

/// Runs `use_word`, if it is not 0, and then `fault_word` with r9 at `ea`,
/// in batches of `budget`. Returns the event data of the interrupt that
/// stopped the thread, and the MSR that it saved.
fn stop(use_word: u32, fault_word: u32, ea: u64, budget: u64) -> (u64, u64) {
    let mut mem = GuestMemory::new(0x1000);
    mem.install_caching_inhibited_region(LOCAL, 0x1_0000, "local", PageSize::Page64K)
        .expect("the region installs");
    let words = [use_word, fault_word];
    let program = if use_word == 0 {
        &words[1..]
    } else {
        &words[..]
    };
    for (i, w) in program.iter().enumerate() {
        let range = ByteRange::new(GuestAddr::new(4 * i as u64), 4).expect("range");
        mem.apply_commit(range, &w.to_be_bytes()).expect("mapped");
    }
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().set_gpr(9, ea);
    let ctx = ExecutionContext::new(&mem);
    for _ in 0..=program.len() {
        let step = unit.run_until_yield(Budget::new(budget), &ctx, &mut Vec::new());
        if step.yield_reason != YieldReason::Fault {
            continue;
        }
        assert_eq!(unit.state().pc, 4 * (program.len() as u64 - 1));
        assert!(unit.state().hash_is_current());
        let msr = GAME_THREAD_MSR | unit.state().units_used();
        let Some(cellgov_effects::FaultKind::Guest(code)) = step.fault else {
            panic!("{fault_word:#010x}: {:?}", step.fault);
        };
        return match PpuFaultClass::of_code(code) {
            Some(PpuFaultClass::ProgramIllegal) => (EVENT_ILLEGAL, msr | SRR1_PROGRAM_ILLEGAL),
            Some(PpuFaultClass::DataStorage) => (EVENT_DATA_STORAGE, msr),
            Some(PpuFaultClass::Alignment) => (EVENT_ALIGNMENT, msr),
            class => panic!("{fault_word:#010x}: {class:?}"),
        };
    }
    panic!("{fault_word:#010x} took no fault");
}

/// One case of the capture, and the state at the thread's stop.
struct Case {
    /// The word that ran before `fault_word`, or 0.
    use_word: u32,
    fault_word: u32,
    /// The value of r9.
    ea: u64,
    event: u64,
    saved_msr: u64,
}

fn capture() -> Vec<Case> {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u32> = payload
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&w| u32::from_be_bytes(w))
        .collect();
    assert_eq!(words.len(), HEADER_WORDS + CASES * CASE_WORDS);
    assert_eq!(words[7], CASES as u32, "the cases that ran");
    words[HEADER_WORDS..]
        .as_chunks::<CASE_WORDS>()
        .0
        .iter()
        .enumerate()
        .map(|(case, w)| {
            assert_eq!(w[2..6], [0, 1, 1, 0], "case {case}: stopped at its fault");
            let double = |i: usize| u64::from(w[i]) << 32 | u64::from(w[i + 1]);
            Case {
                use_word: w[0],
                fault_word: w[1],
                ea: u64::from(w[11]),
                event: double(12),
                saved_msr: double(6),
            }
        })
        .collect()
}

#[test]
fn a_faulting_load_or_store_leaves_the_unit_bits_of_a_title_thread_as_the_console_does() {
    for (case, c) in capture().iter().enumerate() {
        for budget in [1, 64] {
            assert_eq!(
                stop(c.use_word, c.fault_word, c.ea, budget),
                (c.event, c.saved_msr),
                "case {case}: use {:#010x}, fault {:#010x}, budget {budget}",
                c.use_word,
                c.fault_word
            );
        }
    }
}

/// Runs `word` on a thread with supervisor registers, and returns the vector
/// and SRR1 of the interrupt that it takes.
fn supervisor_interrupt(word: u32, msr: u64) -> (u64, u64) {
    let mut mem = GuestMemory::new(0x1000);
    let range = ByteRange::new(GuestAddr::new(0), 4).expect("range");
    mem.apply_commit(range, &word.to_be_bytes())
        .expect("mapped");
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut()
        .set_supervisor(Some(SupervisorState::new(msr)));
    let ctx = ExecutionContext::new(&mem);
    let step = unit.run_until_yield(Budget::new(1), &ctx, &mut Vec::new());
    let interrupt = step
        .local_diagnostics
        .interrupt
        .unwrap_or_else(|| panic!("{word:#010x}: {:?}", step.yield_reason));
    (interrupt.vector, interrupt.srr1)
}

#[test]
fn an_invalid_fp_update_form_on_a_supervisor_thread_saves_the_msr_that_the_console_saves() {
    // The thread runs in real mode, so it needs no page table.
    const TRANSLATION: u64 = MSR_IR | MSR_DR;
    let cases = capture();
    let illegal: Vec<&Case> = cases.iter().filter(|c| c.event == EVENT_ILLEGAL).collect();
    let fp_off = illegal.iter().filter(|c| c.saved_msr & MSR_FP == 0);
    assert_eq!((illegal.len(), fp_off.count()), (10, 9));
    for c in illegal {
        let saved = c.saved_msr & !TRANSLATION;
        assert_eq!(
            supervisor_interrupt(c.fault_word, saved & !SRR1_PROGRAM_ILLEGAL),
            (VECTOR_PROGRAM, saved),
            "{:#010x} after {:#010x}",
            c.fault_word,
            c.use_word
        );
    }
}
