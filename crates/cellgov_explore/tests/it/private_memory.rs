//! The observable includes private memory even when committed memory matches across schedules.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_explore::{explore_window, ExplorationConfig, OutcomeClass};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_time::{Budget, GuestTicks};

const WORD: u64 = 0x40;

fn word() -> ByteRange {
    ByteRange::new(GuestAddr::new(WORD), 4).unwrap()
}

#[derive(Clone)]
struct Writer {
    id: UnitId,
    done: bool,
}

impl ExecutionUnit for Writer {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.done {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.done = true;
        effects.push(Effect::shared_write(
            word(),
            WritePayload::new(vec![0xAB; 4]),
            self.id,
            GuestTicks::ZERO,
        ));
        ExecutionStepResult::spent(YieldReason::Finished, budget)
    }

    fn snapshot(&self) {}
}

/// Writes only private memory, so committed memory cannot distinguish the two orders.
#[derive(Clone)]
struct Reader {
    id: UnitId,
    done: bool,
    local: [u8; 4],
    reports: bool,
}

impl ExecutionUnit for Reader {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        if self.done {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.done = true;
        let bytes = ctx.memory().read(word()).unwrap();
        self.local.copy_from_slice(&bytes);
        effects.push(Effect::SharedReadIntent {
            range: word(),
            source: self.id,
        });
        ExecutionStepResult::spent(YieldReason::Finished, budget)
    }

    fn local_memory_hash(&self) -> Option<u64> {
        self.reports.then(|| {
            let mut hasher = cellgov_mem::Fnv1aHasher::new();
            hasher.write(&self.local);
            hasher.finish()
        })
    }

    fn snapshot(&self) {}
}

fn workload(reader_reports: bool) -> impl FnMut() -> Runtime {
    move || {
        let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(1), 16);
        rt.register_unit_with(|id| Writer { id, done: false });
        rt.register_unit_with(move |id| Reader {
            id,
            done: false,
            local: [0; 4],
            reports: reader_reports,
        });
        rt
    }
}

fn config() -> ExplorationConfig {
    ExplorationConfig {
        max_schedules: 16,
        max_steps_per_run: 100,
    }
}

#[test]
fn a_reader_that_reports_no_private_memory_reads_stable() {
    let result = explore_window(workload(false), &config());
    assert_eq!(result.total_branching_points, 1, "the two units race once");
    assert_eq!(result.outcome, OutcomeClass::ScheduleStable);
    assert_eq!(result.classes_explored, Some(2), "both orders ran");
}

#[test]
fn a_divergence_confined_to_private_memory_is_schedule_sensitive() {
    let result = explore_window(workload(true), &config());
    assert_eq!(result.classes_explored, Some(2), "both orders ran");
    assert_eq!(result.outcome, OutcomeClass::ScheduleSensitive);
}
