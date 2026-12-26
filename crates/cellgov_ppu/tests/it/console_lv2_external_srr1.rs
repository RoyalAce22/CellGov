//! Compares the SRR1 of a thread's boundary interrupts with
//! `lv2_external_srr1`, the SRR1 values that the 4.93 kernel saved when an
//! interrupt stopped a user program that spins.
//!
//! Facts: `lv1.interrupt.external_srr1.bit_33`, `lv1.interrupt.external_srr1.bits_33_and_42`.

use std::collections::BTreeSet;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, ExternalRaiser, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ppu::supervisor::SupervisorState;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_interrupt::{VECTOR_DECREMENTER, VECTOR_EXTERNAL};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_EE, MSR_PR};
use cellgov_time::Budget;

const PROBE: &str = "lv2_external_srr1";

/// The doublewords of the payload.
const WORDS: usize = 160;
/// The doublewords ahead of the tables.
const HEADER_WORDS: usize = 16;
/// The kernel's per-thread records, each with one table per class.
const RECORDS: usize = 2;
/// The SRR0 classes of one record. Class 0 is the spin loop.
const CLASSES: usize = 3;
/// The entries of one table. An entry holds an SRR1, the count of its samples
/// and the first SRR0.
const ENTRIES: usize = 8;
const ENTRY_WORDS: usize = 3;

/// SRR1 bits 33:36 and 42:47, which an interrupt sets for its cause.
///
/// [CBE-Handbook p:244 s:9.5] SRR1 bits 33:36 and 42:47 hold information of the interrupt, and the rest hold the MSR.
pub(crate) const CAUSE_BITS: u64 = 0x783F_0000;

const RFID: u32 = 0x4C00_0024;

/// A DEC value that stays non-negative for every run of these tests.
pub(crate) const FAR_DEC: u32 = 0x7FFF_FFFF;
/// A DEC value with bit 0 set: a decrementer exception exists at once.
const NEGATIVE_DEC: u32 = 0x8000_0000;

/// The console's samples with SRR0 in the spin loop.
struct Console {
    /// The first address of the loop.
    spin: u64,
    /// The SRR1 values, over both hardware threads.
    srr1: BTreeSet<u64>,
}

fn console() -> Console {
    let path = cellgov_micro_suite::required_capture!(PROBE, "cgov_frame.bin");
    let payload = cellgov_micro_suite::frame_payload(&path);
    let words: Vec<u64> = payload
        .as_chunks::<8>()
        .0
        .iter()
        .map(|w| u64::from_be_bytes(*w))
        .collect();
    assert_eq!(words.len(), WORDS, "payload size");
    assert_eq!(words[4], 1, "the locators hold their stock values");
    assert_eq!(words[9], 0, "every SRR1 value found an entry");
    let (spin, end) = (words[6], words[7]);
    let mut srr1 = BTreeSet::new();
    for record in 0..RECORDS {
        for entry in 0..ENTRIES {
            let at = HEADER_WORDS + (record * CLASSES * ENTRIES + entry) * ENTRY_WORDS;
            if words[at + 1] == 0 {
                continue;
            }
            assert!((spin..end).contains(&words[at + 2]), "SRR0 in the loop");
            srr1.insert(words[at]);
        }
    }
    Console { spin, srr1 }
}

/// Memory whose external vector holds an `rfid`. It models a kernel whose
/// handler does nothing.
pub(crate) fn kernel_memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    let range = ByteRange::new(GuestAddr::new(VECTOR_EXTERNAL), 4).expect("a range");
    mem.apply_commit(range, &RFID.to_be_bytes())
        .expect("mapped");
    mem
}

/// A thread at `pc` with MSR `msr` and DEC `dec` at time base 0.
pub(crate) fn thread(pc: u64, msr: u64, dec: u32) -> PpuExecutionUnit {
    let mut registers = SupervisorState::new(msr);
    registers.dec = dec;
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    let state = unit.state_mut();
    state.set_supervisor(Some(registers));
    state.pc = pc;
    unit
}

/// Runs one batch. Returns the vector, SRR0 and SRR1 of the interrupt that
/// ended it, or `None` when no interrupt did.
pub(crate) fn step(unit: &mut PpuExecutionUnit, mem: &GuestMemory) -> Option<(u64, u64, u64)> {
    let mut effects: Vec<Effect> = Vec::new();
    let result = unit.run_until_yield(Budget::new(1), &ExecutionContext::new(mem), &mut effects);
    let taken = result
        .local_diagnostics
        .interrupt
        .map(|r| (r.vector, r.srr0, r.srr1));
    assert_eq!(
        taken.is_some(),
        result.yield_reason == YieldReason::InterruptBoundary
    );
    taken
}

#[test]
fn the_interrupts_of_a_spinning_user_thread_save_the_srr1_values_that_the_console_saved() {
    let console = console();
    let pc = console.spin;
    let msrs: BTreeSet<u64> = console.srr1.iter().map(|v| v & !CAUSE_BITS).collect();
    assert_eq!(msrs.len(), 1, "one MSR in the loop: {msrs:x?}");
    let msr = *msrs.first().expect("a sample");
    assert_eq!(msr & (MSR_EE | MSR_PR), MSR_EE | MSR_PR, "user code");

    let mem = kernel_memory();
    let (vector, srr0, decrementer) =
        step(&mut thread(pc, msr, NEGATIVE_DEC), &mem).expect("the decrementer interrupt");
    assert_eq!((vector, srr0), (VECTOR_DECREMENTER, pc));

    // lv1's handler enters the vector, and a second interrupt finds EE = 0
    // there, so lv1 sets LPCR[MER].
    let mut unit = thread(pc, msr, FAR_DEC);
    assert!(unit.raise_external_exception(ExternalRaiser::Handler));
    assert!(unit.raise_mediated_external_exception());
    let (vector, srr0, direct) = step(&mut unit, &mem).expect("the first interrupt");
    assert_eq!((vector, srr0), (VECTOR_EXTERNAL, pc));

    // The runtime ends the direct exception when the thread takes it.
    assert!(unit.clear_external_exception());
    assert_eq!(step(&mut unit, &mem), None, "the kernel's rfid");
    let (vector, srr0, mediated) = step(&mut unit, &mem).expect("the second interrupt");
    assert_eq!((vector, srr0), (VECTOR_EXTERNAL, pc));

    assert_eq!(
        BTreeSet::from([decrementer, direct, mediated]),
        console.srr1,
        "decrementer {decrementer:#x}, direct {direct:#x}, mediated {mediated:#x}"
    );
}
