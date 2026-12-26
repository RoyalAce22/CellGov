//! The first process of a kernel run, and the records of a traced run.

use cellgov_compare::trace_identity;
use cellgov_core::RuntimeMode;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_interrupt::{VECTOR_DECREMENTER, VECTOR_INSTRUCTION_SEGMENT};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_PR, MSR_RI, MSR_SF};
use cellgov_trace::{TraceLevel, TraceReader, TraceRecord, TRACE_FORMAT_VERSION};

use super::*;
use crate::kernel::from_entry::{run_started_kernel, start_kernel};
use crate::kernel::{run_kernel_traced, FirstProcess, KernelServices};

/// The address that the program gives to its `rfid`. No page maps it.
const PROCESS: u32 = 0x1230;

/// `mfmsr r4; ori r4, r4, MSR_RI; mtmsrd r4; li r3, PROCESS; mtsrr0 r3; mfmsr r4;
/// ori r4, r4, MSR_PR; mtsrr1 r4; rfid`.
///
/// The `mtmsrd` changes the MSR, so one step ends in supervisor state before
/// the `rfid`.
const ENTER_PROCESS: [u32; 9] = [
    0x7C80_00A6,
    0x6084_0000 | MSR_RI as u32,
    0x7C80_0164,
    0x3860_0000 | PROCESS,
    0x7C7A_03A6,
    0x7C80_00A6,
    0x6084_0000 | MSR_PR as u32,
    0x7C9B_03A6,
    0x4C00_0024,
];

/// A kernel that enters the process at its entry, and again at the
/// instruction segment interrupt of the process.
fn entering_elf() -> Vec<u8> {
    let at_vector = (BASE + VECTOR_INSTRUCTION_SEGMENT - ENTRY) / 4;
    let mut code = ENTER_PROCESS.to_vec();
    code.resize(at_vector as usize, B_SELF);
    code.extend(ENTER_PROCESS);
    kernel_elf(&code)
}

#[test]
fn the_first_process_is_the_first_problem_state_entry_and_the_work_counts_both_threads() {
    let elf = entering_elf();
    let run = run_kernel_from_entry(&elf, FW, 50).unwrap();
    let first = run.progress.first_process.expect("a first process");
    let FirstProcess {
        thread,
        from,
        entry,
        step,
        work,
    } = first;
    assert_eq!(
        (thread, from, entry),
        (0, Some(ENTRY + 4 * 8), u64::from(PROCESS))
    );
    assert!(step < run.steps, "step {step} of {}", run.steps);

    let up_to_it = run_kernel_from_entry(&elf, FW, step).unwrap();
    assert_eq!(up_to_it.progress.first_process, Some(first));
    assert_eq!(up_to_it.progress.at_stop, work);
    let before_it = run_kernel_from_entry(&elf, FW, step - 1).unwrap();
    assert_eq!(before_it.progress.first_process, None);
    let earlier = before_it.progress.at_stop;
    assert!(
        earlier.instructions < work.instructions,
        "{earlier:?} {work:?}"
    );

    let (mut rt, threads) = start_kernel(&elf, FW, 50).unwrap();
    let at_stop = run_started_kernel(&mut rt, FW, threads).progress.at_stop;
    let retired: Vec<u64> = rt
        .registry()
        .iter()
        .filter_map(|(_, unit)| unit.as_any().downcast_ref::<PpuExecutionUnit>())
        .map(PpuExecutionUnit::retired_instructions)
        .collect();
    assert!(retired.len() == 2 && !retired.contains(&0), "{retired:?}");
    assert_eq!(
        (at_stop.instructions, at_stop.ticks),
        (retired.iter().sum::<u64>(), rt.time())
    );
}

#[test]
fn a_traced_run_is_the_untraced_run_with_its_state_hashes_and_its_taken_interrupts() {
    let elf = entering_elf();
    let traced = run_kernel_traced(&elf, FW, 50, &KernelServices::default()).unwrap();
    assert_eq!(traced.run, run_kernel_from_entry(&elf, FW, 50).unwrap());

    let (mut rt, threads) = start_kernel(&elf, FW, 50).unwrap();
    rt.set_mode(RuntimeMode::DeterminismCheck);
    run_started_kernel(&mut rt, FW, threads);
    assert_eq!(
        (traced.memory_hash, traced.sync_hash),
        (rt.committed_memory_hash(), rt.sync_state_hash())
    );

    let interrupts: Vec<_> = TraceReader::new(&traced.records)
        .filter_map(|record| match record.expect("a record") {
            TraceRecord::InterruptDelivered {
                vector,
                srr0,
                srr1,
                thread,
                ..
            } => Some((vector, srr0, srr1 & (MSR_SF | MSR_PR), thread)),
            _ => None,
        })
        .collect();
    // The decrementer starts at 0, so it is negative at the second entry.
    let from_process = [VECTOR_INSTRUCTION_SEGMENT, VECTOR_DECREMENTER]
        .map(|vector| (vector, u64::from(PROCESS), MSR_SF | MSR_PR, Some(0)));
    assert_eq!(interrupts.get(..2), Some(&from_process[..]));

    let header = trace_identity(&traced.records).expect("a trace header");
    assert_eq!(header.format_version, TRACE_FORMAT_VERSION);
    let kept_other = TraceReader::new(&traced.records)
        .skip(1)
        .map(|record| record.expect("a record").level())
        .find(|&level| level != TraceLevel::Scheduling);
    assert_eq!(kept_other, None);
}

#[test]
fn a_started_kernel_filters_no_trace_level_so_a_full_trace_shows_its_commits_and_hashes() {
    let (mut rt, threads) = start_kernel(&entering_elf(), FW, 50).unwrap();
    rt.set_mode(RuntimeMode::FullTrace);
    run_started_kernel(&mut rt, FW, threads);
    let levels: Vec<_> = TraceReader::new(rt.trace().bytes())
        .map(|record| record.expect("a record").level())
        .collect();
    for level in [
        TraceLevel::Scheduling,
        TraceLevel::Effects,
        TraceLevel::Commits,
        TraceLevel::Hashes,
    ] {
        assert!(levels.contains(&level), "no {level:?} record");
    }
}
