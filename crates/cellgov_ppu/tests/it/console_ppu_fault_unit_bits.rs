//! Replays `ppu_fault_unit_bits` on a thread without supervisor registers.
//! The 4.93 capture supplies the saved MSR of a thread that a data storage,
//! an alignment or an illegal-instruction interrupt stopped.

use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize};
use cellgov_ppu::{PpuExecutionUnit, PpuFaultClass};
use cellgov_ps3_abi::hw::ppu_interrupt::SRR1_PROGRAM_ILLEGAL;
use cellgov_ps3_abi::hw::ppu_supervisor::GAME_THREAD_MSR;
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

#[test]
fn a_faulting_load_or_store_leaves_the_unit_bits_of_a_title_thread_as_the_console_does() {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u32> = payload
        .chunks_exact(4)
        .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
        .collect();
    assert_eq!(words.len(), HEADER_WORDS + CASES * CASE_WORDS);
    assert_eq!(words[7], CASES as u32, "the cases that ran");
    for (case, w) in words[HEADER_WORDS..].chunks_exact(CASE_WORDS).enumerate() {
        assert_eq!(w[2..6], [0, 1, 1, 0], "case {case}: stopped at its fault");
        let double = |i: usize| u64::from(w[i]) << 32 | u64::from(w[i + 1]);
        for budget in [1, 64] {
            assert_eq!(
                stop(w[0], w[1], u64::from(w[11]), budget),
                (double(12), double(6)),
                "case {case}: use {:#010x}, fault {:#010x}, budget {budget}",
                w[0],
                w[1]
            );
        }
    }
}
