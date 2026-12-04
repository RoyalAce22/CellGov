//! Helpers that several integration test modules share.

use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_spu::SpuExecutionUnit;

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

/// Asserts that CellGov has no difference from the console, and lists
/// each difference when it has one.
#[track_caller]
pub(crate) fn assert_no_differences(diffs: &[String]) {
    assert!(
        diffs.is_empty(),
        "{} differences:\n{}",
        diffs.len(),
        diffs.join("\n")
    );
}
