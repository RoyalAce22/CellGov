//! What a step reports when the thread goes from supervisor state to a
//! program.

use super::interrupt_support::*;
use crate::PpuExecutionUnit;
use cellgov_event::UnitId;
use cellgov_exec::ProblemStateEntry;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_PR;

/// The first instruction of the program.
const PROGRAM: u64 = SEGMENT + 0x1000;
const R3: u64 = 0xFFFF_FFFF_8001_0002;
const R13: u64 = 0x1234;
/// `mtmsr r9`.
const MTMSR_R9: u32 = 0x7D20_0124;

/// A thread at [`CODE`] whose `rfid` goes to [`PROGRAM`] with the MSR `srr1`.
fn returning_unit(r1: u64, srr1: u64) -> PpuExecutionUnit {
    let mut unit = kernel_unit(KERNEL_MSR);
    let state = unit.state_mut();
    for (register, value) in [(1, r1), (3, R3), (9, srr1), (13, R13)] {
        state.set_gpr(register, value);
    }
    state.update_supervisor(|s| (s.srr0, s.srr1) = (PROGRAM, srr1));
    unit
}

fn entry_after(unit: &mut PpuExecutionUnit, mem: &GuestMemory) -> Option<ProblemStateEntry> {
    let (step, _) = run(unit, mem, 64);
    step.local_diagnostics
        .problem_state_entry
        .map(|entry| *entry)
}

#[test]
fn a_change_to_problem_state_reports_the_registers_by_any_instruction_that_makes_it() {
    let (in_segment, outside) = (SEGMENT + 0x1800, NO_SEGMENT + 0x1800);
    let program = KERNEL_MSR | MSR_PR;
    let cases = [
        (
            "mtmsr",
            MTMSR_R9,
            in_segment,
            program,
            Some((CODE + 4, Some(VSID))),
        ),
        (
            "mtmsrd",
            mtmsrd(9, false),
            in_segment,
            program,
            Some((CODE + 4, Some(VSID))),
        ),
        (
            "rfid",
            RFID,
            in_segment,
            program,
            Some((PROGRAM, Some(VSID))),
        ),
        (
            "rfid to supervisor state",
            RFID,
            in_segment,
            KERNEL_MSR,
            None,
        ),
        (
            "rfid with no SLB entry",
            RFID,
            outside,
            program,
            Some((PROGRAM, None)),
        ),
    ];
    for (name, word, r1, srr1, expected) in cases {
        let mem = memory(&[word, NOP]);
        let mut unit = returning_unit(r1, srr1);
        let expected = expected.map(|(pc, vsid)| ProblemStateEntry {
            pc,
            r1,
            r3: R3,
            r13: R13,
            vsid,
        });
        assert_eq!(entry_after(&mut unit, &mem), expected, "{name}");
    }
}

#[test]
fn a_program_that_changes_r3_or_makes_a_call_reports_no_entry_and_changes_no_earlier_one() {
    let mut mem = memory(&[RFID]);
    map_page(&mut mem, 1, 0x2_1000, 2);
    put_words(&mut mem, 0x2_1000, &[addi(3, 0, 7), SC]);
    let mut unit = returning_unit(SEGMENT + 0x1800, KERNEL_MSR | MSR_PR);
    // Slot 0 of the SLB serves the program too.
    let entry = entry_after(&mut unit, &mem).expect("an entry");
    assert_eq!((entry.pc, entry.r3), (PROGRAM, R3));

    // The decrementer interrupt waits, so the program runs to its `sc`.
    unit.state_mut().update_supervisor(|s| s.dec = 0x7FFF_FFFF);
    let mut taken = Vec::new();
    for _ in 0..4 {
        let (step, _) = run(&mut unit, &mem, 64);
        assert_eq!(step.local_diagnostics.problem_state_entry, None);
        taken.extend(step.local_diagnostics.interrupt.map(|i| i.srr0));
        if !taken.is_empty() {
            break;
        }
    }
    assert_eq!(taken, [PROGRAM + 8]);
    assert_eq!(unit.state().gpr[3], 7);
}

#[test]
fn the_report_keeps_the_r3_of_the_kernel_when_r3_changes_before_the_step_ends() {
    let mut unit = returning_unit(SEGMENT + 0x1800, KERNEL_MSR | MSR_PR);
    let state = unit.state_mut();
    let mut effects = Vec::new();
    let mut stores = crate::store_buffer::StoreBuffer::new();
    for word in [RFID, addi(3, 0, 7)] {
        let insn = crate::decode::decode(word).expect("a known word");
        crate::exec::execute(&insn, state, UnitId::new(0), &[], &mut effects, &mut stores);
    }
    assert_eq!(state.gpr[3], 7);
    let entry = state.problem_state_entry.as_ref().expect("an entry");
    assert_eq!(entry.r3, R3);
}
