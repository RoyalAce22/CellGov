//! A pending transfer orders only the steps whose accesses conflict with its ranges.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::Runtime;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_explore::execution::Execution;
use cellgov_explore::observer::observe_decisions;
use cellgov_explore::util::StopReason;
use cellgov_explore::{explore_optimal, ExplorationConfig, StepFootprint};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_testkit::world::DmaSubmitter;
use cellgov_time::Budget;

/// Neither writer touches these ends, and the submitter's seed write precedes the window.
const DMA_SRC: u64 = 0;
const DMA_DST: u64 = 128;

const FIRST_WORD: u64 = 32;
const SECOND_WORD: u64 = 64;

const SUBMITTER: UnitId = UnitId::new(0);
const FIRST: UnitId = UnitId::new(1);
const SECOND: UnitId = UnitId::new(2);

fn writer(id: UnitId, addr: u64) -> FakeIsaUnit {
    FakeIsaUnit::new(
        id,
        vec![
            FakeOp::LoadImm(0xAA),
            FakeOp::SharedStore { addr, len: 4 },
            FakeOp::End,
        ],
    )
}

/// Open the window after the enqueue step, which sets the landing tick and legitimately conflicts with the flight.
fn two_writers_beside_a_transfer() -> Runtime {
    let src = ByteRange::new(GuestAddr::new(DMA_SRC), 4).unwrap();
    let dst = ByteRange::new(GuestAddr::new(DMA_DST), 4).unwrap();
    let mut rt = Runtime::new(GuestMemory::new(256), Budget::new(2), 400);
    rt.register_unit_with(|id| DmaSubmitter::new(id, src, dst, vec![0xde, 0xad, 0xbe, 0xef]));
    let first = rt.register_unit_with(|id| writer(id, FIRST_WORD));
    let second = rt.register_unit_with(|id| writer(id, SECOND_WORD));
    assert_eq!(
        (first, second),
        (FIRST, SECOND),
        "registration order moved the writers",
    );
    let mut step = rt.step().expect("the submitter runs first");
    assert_eq!(
        step.unit, SUBMITTER,
        "registration order moved the submitter"
    );
    rt.commit_step(&mut step).expect("the enqueue commits");
    rt
}

#[test]
fn a_transfer_in_flight_does_not_make_disjoint_writers_conflict() {
    let mut rt = two_writers_beside_a_transfer();
    let (log, stop) = observe_decisions(&mut rt);
    assert_eq!(stop, StopReason::Stalled);

    // Verify a transfer remains pending so the workload exercises in-flight pruning.
    assert!(
        log.points()
            .iter()
            .any(|point| !point.footprint.inflight_dma_ranges.is_empty()),
        "some step ran while the transfer was in flight",
    );

    let execution = Execution::from_log(&log);
    assert!(
        execution.units_independent(FIRST, SECOND),
        "the two writers touch disjoint words and neither touches the transfer",
    );
}

#[test]
fn the_search_runs_one_class_over_the_disjoint_writers() {
    let result = explore_optimal(two_writers_beside_a_transfer, &ExplorationConfig::default());
    assert_eq!(result.baseline_stop, StopReason::Stalled);
    assert_eq!(
        (result.schedules.len(), result.classes_explored),
        (0, Some(1)),
        "nothing conflicts, so the search owes no reversal and covers the one class",
    );
}

#[test]
fn an_inflight_landing_pairs_with_a_reservation_on_the_line_it_covers() {
    // A completion clears other units' reservations on the line, so its order can decide a conditional store.
    let dst = ByteRange::new(GuestAddr::new(DMA_DST), 4).unwrap();
    let during = StepFootprint {
        inflight_dma_ranges: vec![dst],
        ..StepFootprint::default()
    };
    let holder = StepFootprint::from_effects(&[Effect::ReservationAcquire {
        line_addr: DMA_DST,
        source: FIRST,
    }]);
    assert!(during.conflicts(&holder));
    assert!(holder.conflicts(&during), "the rule reads both directions");

    let elsewhere = StepFootprint::from_effects(&[Effect::ReservationAcquire {
        line_addr: DMA_DST + 128,
        source: FIRST,
    }]);
    assert!(
        !during.conflicts(&elsewhere),
        "a reservation on another line keeps its entry whatever the landing",
    );
}
