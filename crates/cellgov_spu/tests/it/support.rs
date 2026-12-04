//! Helpers that several integration test modules share.

use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::SPU_STATUS_P;
use cellgov_spu::SpuExecutionUnit;
use cellgov_time::Budget;

/// The SPU execution unit that `rt` registers as `unit`.
pub(crate) fn spu(rt: &Runtime, unit: UnitId) -> &SpuExecutionUnit {
    rt.registry()
        .get(unit)
        .and_then(|unit| unit.as_any().downcast_ref::<SpuExecutionUnit>())
        .expect("the SPU unit")
}

/// A new SPU `id` with `program` at local store address 0. Each
/// `(reg, value)` pair splats `value` into register `reg`.
pub(crate) fn loaded_spu(id: UnitId, program: &[u32], regs: &[(u8, u32)]) -> SpuExecutionUnit {
    let mut spu = SpuExecutionUnit::new(id);
    let state = spu.state_mut();
    for (i, word) in program.iter().enumerate() {
        state.ls[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    for &(reg, value) in regs {
        state.set_reg_word_splat(reg, value);
    }
    spu
}

/// Steps and commits `rt` until `unit` finishes.
///
/// # Panics
///
/// Panics when `unit` does not finish within `steps` steps.
pub(crate) fn run_to_stop(rt: &mut Runtime, unit: UnitId, steps: u32) {
    for _ in 0..steps {
        if rt.registry().effective_status(unit) == Some(UnitStatus::Finished) {
            return;
        }
        let mut step = rt.step().expect("the SPU runs");
        rt.commit_step(&mut step).expect("the step commits");
    }
    panic!("the SPU never stopped");
}

/// The big-endian words of the capture of `probe`, or `None` when it has no
/// capture under the reference profile.
pub(crate) fn words(probe: &str) -> Option<Vec<u32>> {
    let path = cellgov_micro_suite::reference_capture!(probe, "observation.json")?;
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    Some(
        observation.memory_regions[0]
            .data
            .chunks(4)
            .map(|w| u32::from_be_bytes(w.try_into().expect("4 bytes")))
            .collect(),
    )
}

/// The end of a probe program as the console records it.
pub(crate) struct ConsoleEnd {
    /// SPU_Status at the stop.
    pub(crate) status: u32,
    /// SPU_NPC at the stop.
    pub(crate) npc: u32,
    /// The class 0 interrupt status.
    pub(crate) class0: u64,
    /// The result words that the program stores.
    pub(crate) results: Vec<u32>,
}

/// The console end of `probe`, whose capture holds an eight-word header and
/// then `results` result words, or `None` when it has no capture under the
/// reference profile.
///
/// # Panics
///
/// Panics when the capture has a different length, or when the probe did
/// not run every step.
pub(crate) fn console_end(probe: &str, results: usize) -> Option<ConsoleEnd> {
    let p = words(probe)?;
    assert_eq!(p.len(), 8 + results, "{probe}: the capture's words");
    assert_eq!((p[0], p[1]), (0, 0), "{probe}: the probe ran every step");
    Some(ConsoleEnd {
        status: p[4],
        npc: p[5],
        class0: u64::from(p[6]) << 32 | u64::from(p[7]),
        results: p[8..].to_vec(),
    })
}

/// Asserts that the console stopped at `stop 0x2000` and latched no SPU
/// error.
#[track_caller]
pub(crate) fn assert_console_stop(end: &ConsoleEnd) {
    assert_eq!(
        end.status,
        0x2000 << 16 | SPU_STATUS_P,
        "the console stopped at 0x2000"
    );
    assert_eq!(end.class0, 0, "the console latched no SPU error");
}

/// The local store address of a probe program's first input set.
const PROBE_INPUTS_AT: usize = 0x1000;

/// The local store address of a probe program's result words.
const PROBE_OUT_AT: usize = 0x1400;

/// The word that fills each result slot before the program runs.
const PROBE_UNSTORED: u32 = 0xEEEE_EEEE;

/// Runs `program` from local store address 0 until it stops, and returns
/// (SPU_Status, SPU_NPC) at the stop and the `results` result words.
/// Input set `k` is three quadwords (RT, RA, RB) at
/// `0x1000 + 48 * k`; the program stores its result words from 0x1400.
///
/// # Panics
///
/// Panics when the SPU does not finish within a budget of 1000.
pub(crate) fn run_probe_program(
    program: &[u32],
    inputs: &[[[u32; 4]; 3]],
    results: usize,
) -> ((u32, u32), Vec<u32>) {
    let mut spu = SpuExecutionUnit::new(UnitId::new(0));
    let ls = &mut spu.state_mut().ls;
    put_words(ls, 0, program);
    for (k, set) in inputs.iter().enumerate() {
        for (j, quad) in set.iter().enumerate() {
            put_words(ls, PROBE_INPUTS_AT + (3 * k + j) * 16, quad);
        }
    }
    put_words(ls, PROBE_OUT_AT, &vec![PROBE_UNSTORED; results]);
    let mem = GuestMemory::new(0x1000);
    let mut effects = Vec::new();
    let result = spu.run_until_yield(
        Budget::new(1000),
        &ExecutionContext::new(&mem),
        &mut effects,
    );
    assert_eq!(result.yield_reason, YieldReason::Finished);
    let stop = spu.stop_registers().expect("a stopped SPU");
    let ls = &spu.state().ls;
    let words = (0..results)
        .map(|k| {
            let at = PROBE_OUT_AT + 4 * k;
            u32::from_be_bytes(ls[at..at + 4].try_into().expect("4 bytes"))
        })
        .collect();
    ((stop.status, stop.npc), words)
}

/// Writes `words` big-endian into `ls` from address `at`.
fn put_words(ls: &mut [u8], at: usize, words: &[u32]) {
    for (i, w) in words.iter().enumerate() {
        ls[at + i * 4..at + i * 4 + 4].copy_from_slice(&w.to_be_bytes());
    }
}

/// Asserts that each four-word case of `cellgov` equals the same case of
/// `console`. The message of a failing case is `case(c)` for its index `c`.
#[track_caller]
pub(crate) fn assert_cases(cellgov: &[u32], console: &[u32], case: impl Fn(usize) -> String) {
    assert_eq!(cellgov.len(), console.len(), "the result words");
    for (c, (ours, theirs)) in cellgov.chunks(4).zip(console.chunks(4)).enumerate() {
        assert_eq!(ours, theirs, "{}", case(c));
    }
}

/// The quadword that holds `slots` as big-endian words.
pub(crate) fn quad(slots: [u32; 4]) -> [u8; 16] {
    let mut bytes = [0; 16];
    for (chunk, slot) in bytes.chunks_mut(4).zip(slots) {
        chunk.copy_from_slice(&slot.to_be_bytes());
    }
    bytes
}

/// The four big-endian words of the quadword `bytes`.
pub(crate) fn slots(bytes: [u8; 16]) -> [u32; 4] {
    std::array::from_fn(|i| u32::from_be_bytes(bytes[i * 4..i * 4 + 4].try_into().expect("4")))
}

/// Asserts that CellGov has no difference from the console.
#[track_caller]
pub(crate) fn assert_no_differences(diffs: &[String]) {
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
