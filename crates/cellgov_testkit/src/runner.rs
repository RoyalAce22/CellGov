//! Runs scenario fixtures to a [`ScenarioOutcome`] and records their trace and final state.

use std::collections::BTreeMap;

use crate::fixtures::ScenarioFixture;
use cellgov_core::{AddressSpaceId, CommitError, MfcException, Runtime, StepError};
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, Region, RegionAccess};
use cellgov_trace::StateHash;

/// How a scenario run terminated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScenarioOutcome {
    /// Scheduler empty: every unit finished or blocked, and none faulted.
    /// Expected terminal state for well-formed scenarios.
    Stalled,
    /// The scheduler emptied after a fault. [`ScenarioResult::first_fault`] names it.
    Faulted,
    /// Max-steps cap fired before the scheduler emptied. Treated as failure.
    MaxStepsExceeded,
    /// The guest clock overflowed, an invariant violation. The trace and
    /// hashes stay available for inspection.
    TimeOverflow,
    /// The commit pipeline refused the step, so the runner dispatches no syscall and lands no queued transfer.
    CommitRefused(CommitError),
    /// The caller received no answer to a refused hypercall. No queued transfer lands.
    HypercallRefused(cellgov_lv1::HypercallRefusal),
    /// The register file refused the DMA window change, so neither its write nor queued transfers land.
    HostWriteUnsettled(cellgov_core::UnsettledHostWrite),
}

/// Structured result of a scenario run; the assertion surface for tests.
#[derive(Debug, Clone)]
pub struct ScenarioResult {
    /// How the run terminated.
    pub outcome: ScenarioOutcome,
    /// Successful `Runtime::step` calls. Excludes the final failing call.
    /// It counts a step whose commit the pipeline refused.
    pub steps_taken: usize,
    /// Binary trace bytes. Decode with [`cellgov_trace::TraceReader`].
    pub trace_bytes: Vec<u8>,
    /// Committed-memory hash at end of run.
    pub final_memory_hash: StateHash,
    /// Unit-status hash at end of run.
    pub final_unit_status_hash: StateHash,
    /// Combined sync-registry hash; see [`cellgov_core::Runtime::sync_state_hash`].
    pub final_sync_hash: StateHash,
    /// Base-0 region bytes at end of run. Auxiliary regions not included.
    pub final_memory: Vec<u8>,
    /// Copies of the final address spaces, independent of the pooled memory.
    /// Holding them does not block a memory reset.
    pub final_spaces: BTreeMap<AddressSpaceId, GuestMemory>,
    /// The first host invariant break recorded during the run, as one line.
    pub first_invariant_break: Option<String>,
    /// The unit that faulted first, and its fault.
    pub first_fault: Option<(UnitId, FaultKind)>,
    /// The first MFC exception recorded for the host, regardless of the run outcome.
    pub mfc_exception: Option<MfcException>,
}

/// Copy a space's regions into fresh backing, keeping each region's
/// access mode so a read through the copy resolves as it does in the
/// source.
fn deep_copy(mem: &GuestMemory) -> GuestMemory {
    let regions = mem
        .regions()
        .map(|r| {
            Region::with_access(
                r.base(),
                r.bytes().len(),
                r.label(),
                r.page_size(),
                r.access(),
            )
        })
        .collect();
    let mut copy =
        GuestMemory::from_regions(regions).expect("copying non-overlapping regions cannot overlap");
    for r in mem.regions() {
        if r.access() != RegionAccess::ReadWrite {
            // The commit pipeline refuses writes here, so the destination's fresh zeros already match.
            debug_assert!(
                r.bytes().iter().all(|&b| b == 0),
                "reserved region {} holds non-zero bytes",
                r.label()
            );
            continue;
        }
        let range = ByteRange::new(GuestAddr::new(r.base()), r.size())
            .expect("a mapped region's range fits the address space");
        copy.apply_commit(range, r.bytes())
            .expect("the copy maps every range the source does");
    }
    copy
}

/// Drive a scenario fixture to completion via the canonical path.
pub fn run(fixture: ScenarioFixture) -> ScenarioResult {
    let memory = GuestMemory::new(fixture.memory_size);
    let (result, _mem) = run_internal(fixture, memory);
    result
}

/// Caches one `GuestMemory` for repeated runs at a single size.
/// Use a separate pool per thread.
#[derive(Debug, Default)]
pub struct MemoryPool {
    cached: Option<GuestMemory>,
}

impl MemoryPool {
    /// Empty pool; first call to a pooled runner allocates the
    /// backing `GuestMemory`.
    pub fn new() -> Self {
        Self { cached: None }
    }
}

/// Drive a scenario fixture using a pooled [`GuestMemory`]. The
/// cached memory is reset via [`GuestMemory::reset_for_reuse`]
/// (`O(touched pages)`); a size mismatch discards the cache and
/// allocates fresh.
///
/// # Panics
///
/// Panics if the pooled memory's `Arc<Vec<u8>>` backing is held by
/// an outstanding snapshot at reset time.
pub fn run_pooled(fixture: ScenarioFixture, pool: &mut MemoryPool) -> ScenarioResult {
    let memory = match pool.cached.take() {
        Some(mut mem) if mem.size() == fixture.memory_size as u64 => {
            mem.reset_for_reuse();
            mem
        }
        _ => GuestMemory::new(fixture.memory_size),
    };
    let (result, mem) = run_internal(fixture, memory);
    pool.cached = Some(mem);
    result
}

fn run_internal(fixture: ScenarioFixture, memory: GuestMemory) -> (ScenarioResult, GuestMemory) {
    let mut memory = memory;
    (fixture.seed_memory)(&mut memory);
    let mut rt = Runtime::new(memory, fixture.budget, fixture.max_steps);
    (fixture.register)(&mut rt);

    let mut first_fault = None;
    let outcome = loop {
        match rt.step() {
            Ok(mut step) => {
                if first_fault.is_none() {
                    first_fault = step.result.fault.map(|fault| (step.unit, fault));
                }
                if let Err(e) = rt.commit_step(&mut step) {
                    break ScenarioOutcome::CommitRefused(e);
                }
            }
            Err(StepError::NoRunnableUnit) | Err(StepError::AllBlocked) => {
                break if first_fault.is_some() {
                    ScenarioOutcome::Faulted
                } else {
                    ScenarioOutcome::Stalled
                };
            }
            Err(StepError::MaxStepsExceeded) => break ScenarioOutcome::MaxStepsExceeded,
            Err(StepError::TimeOverflow) => break ScenarioOutcome::TimeOverflow,
            Err(StepError::HypercallRefused) => {
                let refusal = rt.hypervisor().refusal();
                break ScenarioOutcome::HypercallRefused(
                    refusal.expect("a hypercall refusal stop has a latched refusal"),
                );
            }
            Err(StepError::HostWriteUnsettled) => {
                let stop = rt.unsettled_host_write();
                break ScenarioOutcome::HostWriteUnsettled(
                    stop.expect("an unsettled host-write stop has a latched record"),
                );
            }
            Err(StepError::SpuMfcRefused) => {
                unreachable!("no scenario puts an SPU behind the area of a physical SPU");
            }
            Err(StepError::SchedulerNotReinstalled) => {
                // The runner builds a fresh runtime and never calls
                // restore_into, so this arm is unreachable.
                unreachable!("testkit runner does not call Runtime::restore_into");
            }
        }
    };

    // Drain pending DMA before the snapshot unless a refusal stopped the run.
    // A refused commit dispatches no syscall, so it leaves no latched refusal.
    let commit_refused = matches!(outcome, ScenarioOutcome::CommitRefused(_));
    if rt.landed_refusal().is_none() && !commit_refused {
        rt.drain_pending_dma();
    }

    let result = ScenarioResult {
        outcome,
        steps_taken: rt.steps_taken(),
        trace_bytes: rt.trace().bytes().to_vec(),
        final_memory_hash: StateHash::new(rt.committed_memory_hash()),
        final_unit_status_hash: StateHash::new(rt.registry().status_hash()),
        final_sync_hash: StateHash::new(rt.sync_state_hash()),
        final_memory: rt.memory().as_bytes().to_vec(),
        final_spaces: rt
            .address_spaces()
            .map(|(id, mem)| (id, deep_copy(mem)))
            .collect(),
        first_invariant_break: rt.lv2_host().observability().first_invariant_break_line(),
        first_fault,
        mfc_exception: rt.take_mfc_exception(),
    };
    let mem = rt.into_memory();
    (result, mem)
}

#[cfg(test)]
#[path = "tests/runner_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/deep_copy_tests.rs"]
mod deep_copy_tests;

#[cfg(test)]
#[path = "tests/runner_commit_refusal_tests.rs"]
mod commit_refusal_tests;

#[cfg(test)]
#[path = "tests/runner_unsettled_tests.rs"]
mod unsettled_tests;

#[cfg(test)]
#[path = "tests/runner_stop_drain_tests.rs"]
mod stop_drain_tests;
