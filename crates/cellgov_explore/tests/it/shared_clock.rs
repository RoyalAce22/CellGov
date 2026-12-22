//! A lagging runnable unit can hold a DMA completion past a faster unit's store.
//! The in-flight ranges record that dependency even when the lagging step touches no shared resource.

use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_explore::config::ExplorationConfig;
use cellgov_explore::execution::Execution;
use cellgov_explore::explorer::explore_window;
use cellgov_explore::observer::observe_decisions;
use cellgov_explore::prescribed::PrescribedScheduler;
use cellgov_explore::util::{run_to_stall, StopReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_testkit::world::{CountingUnit, DmaSubmitter, WritingUnit};
use cellgov_time::Budget;

const SUBMITTER: UnitId = UnitId::new(0);
const WRITER: UnitId = UnitId::new(1);
const COUNTER: UnitId = UnitId::new(2);
const STEP_CAP: usize = 400;
/// The checked store starts at tick 42, past the completion tick of 39.
const WRITER_STEPS: u64 = 7;
const COUNTER_STEPS: u64 = 8;
const TRANSFERRED: [u8; 4] = [0xde, 0xad, 0xbe, 0xef];

/// Budget 7 puts the completion at tick 39, between the writer's starts at ticks 35 and 42.
const LATENCY: u64 = 32;
const BUDGET: u64 = 7;

fn destination() -> ByteRange {
    ByteRange::new(GuestAddr::new(128), 4).expect("destination range")
}

fn workload() -> Runtime {
    assert_eq!(
        cellgov_core::DEFAULT_DMA_LATENCY_TICKS.raw(),
        LATENCY,
        "the workspace latency is what places the completion between the writer's \
         last two positions",
    );
    let src = ByteRange::new(GuestAddr::new(0), 4).expect("source range");
    let dst = destination();
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(BUDGET), STEP_CAP);
    let submitter =
        rt.register_unit_with(|id| DmaSubmitter::new(id, src, dst, TRANSFERRED.to_vec()));
    assert_eq!(
        submitter, SUBMITTER,
        "registration order moved the submitter"
    );
    let writer = rt.register_unit_with(|id| WritingUnit::new(id, WRITER_STEPS, dst));
    let counter = rt.register_unit_with(|id| CountingUnit::new(id, COUNTER_STEPS));
    assert_eq!(writer, WRITER, "registration order moved the writer");
    assert_eq!(counter, COUNTER, "registration order moved the counter");
    rt
}

fn run_with(overrides: Vec<Option<UnitId>>) -> (u64, Vec<u8>) {
    let mut rt = workload();
    rt.set_scheduler(PrescribedScheduler::new(overrides));
    assert_eq!(
        run_to_stall(&mut rt, STEP_CAP),
        StopReason::Stalled,
        "the workload runs itself out under every schedule the witness takes",
    );
    let landed = rt
        .memory()
        .read(destination())
        .expect("destination mapped")
        .to_vec();
    (rt.committed_memory_hash(), landed)
}

/// Submit first so the transfer stays in flight during the stores and the counter can delay completion.
fn writer_first() -> Vec<Option<UnitId>> {
    let mut schedule = vec![Some(SUBMITTER)];
    schedule.extend(std::iter::repeat_n(Some(WRITER), WRITER_STEPS as usize));
    schedule
}

#[test]
fn a_store_run_ahead_of_the_lagging_counter_changes_committed_memory() {
    let (default_hash, default_bytes) = run_with(Vec::new());
    let (moved_hash, moved_bytes) = run_with(writer_first());
    assert_ne!(default_hash, moved_hash);
    assert_eq!(
        default_bytes, [WRITER_STEPS as u8; 4],
        "by default the transfer lands before unit 1's last store",
    );
    assert_eq!(
        moved_bytes, TRANSFERRED,
        "the counter's clock holds the landing back past a store run ahead of it",
    );
}

#[test]
fn the_relation_holds_the_pair_that_decides_it_apart() {
    let mut rt = workload();
    let (log, stop) = observe_decisions(&mut rt);
    assert_eq!(
        stop,
        StopReason::Stalled,
        "a prefix of the schedule answers for no pair",
    );
    let execution = Execution::from_log(&log);
    assert!(
        !execution.units_independent(WRITER, COUNTER),
        "the counter runs while the transfer is in flight and the writer stores over \
         where it lands, so the order matters",
    );
}

#[test]
fn the_verdict_reads_schedule_sensitive() {
    let result = explore_window(workload, &ExplorationConfig::default());
    assert_eq!(
        result.outcome,
        cellgov_explore::classify::OutcomeClass::ScheduleSensitive,
    );
    assert_eq!(
        result.baseline_stop,
        StopReason::Stalled,
        "the baseline runs the workload out",
    );

    let (diverging, _) = run_with(writer_first());
    assert_ne!(result.baseline_hash, diverging);
    assert!(
        result
            .schedules
            .iter()
            .any(|record| !record.truncated && record.memory_hash == diverging),
        "the search reached the schedule that lands the transfer last",
    );
}
