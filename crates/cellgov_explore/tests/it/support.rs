//! Builders and checks that several integration test modules share.

use cellgov_core::Runtime;
use cellgov_event::UnitId;
use cellgov_explore::execution::Execution;
use cellgov_explore::observer::observe_decisions;

#[path = "../../src/tests/fake_isa_support.rs"]
#[expect(
    dead_code,
    reason = "the unit tests build writers_runtime workloads; no integration test does"
)]
mod fake_isa;

pub(crate) use fake_isa::{fake_isa_runtime, store_then_end};

/// Two units and the reason the relation must answer for them as it does.
pub(crate) type UnitPair = (UnitId, UnitId, &'static str);

/// Observes one run of `rt` and checks the relation over its execution.
///
/// Each `conflicts` pair must be dependent, and the `control` pair must be
/// independent. The control pair is a parameter of its own, so no call can
/// omit it: without it, a relation that pairs every step with every other
/// passes every conflict row. Each unit of a conflict pair must also have
/// run a step, because [`Execution::units_independent`] reads a unit with
/// no step as dependent.
///
/// # Panics
///
/// Panics when `conflicts` is empty, when the run stops on a prefix, when
/// a conflict unit ran no step, or when a pair has the wrong answer. The
/// message names the pair and its reason.
pub(crate) fn assert_relation(rt: &mut Runtime, conflicts: &[UnitPair], control: UnitPair) {
    assert!(!conflicts.is_empty(), "the check needs a conflict pair");
    let (log, stop) = observe_decisions(rt);
    assert!(!stop.is_truncated(), "a prefix answers for no pair: {stop}");
    let execution = Execution::from_log(&log);
    for &(a, b, why) in conflicts {
        for unit in [a, b] {
            assert!(
                execution.events_of(unit).next().is_some(),
                "conflict pair ({a:?}, {b:?}) stands on nothing: {unit:?} ran no step: {why}",
            );
        }
        assert!(
            !execution.units_independent(a, b),
            "conflict pair ({a:?}, {b:?}) reads independent: {why}",
        );
    }
    let (a, b, why) = control;
    assert!(
        execution.units_independent(a, b),
        "control pair ({a:?}, {b:?}) reads dependent: {why}",
    );
}
