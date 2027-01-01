//! Which invariant breaks the LV2 host logged while it answered a call.

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_lv2::Lv2Request;
use cellgov_mem::GuestMemory;
use cellgov_time::Budget;

use crate::runtime::Runtime;

/// A caller. The test gives its call to the host with no step.
#[derive(Clone)]
struct Caller(UnitId);

impl ExecutionUnit for Caller {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.0
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

#[test]
fn only_a_break_of_the_answer_itself_is_marked_as_one() {
    let mut rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 1);
    let unit = rt.register_unit_with(Caller);
    let log = |rt: &mut Runtime, site| {
        rt.lv2_host_mut()
            .log_invariant_break(site, format_args!("around the call"));
    };
    log(&mut rt, "test.before");
    // The host refuses this call with a break.
    let refused = Lv2Request::Malformed {
        number: 1,
        reason: "a wide argument",
        args: [0; 8],
    };
    rt.dispatch_lv2_request(refused, unit);
    log(&mut rt, "test.after");
    rt.drain_invariant_breaks_of(Some(unit), None);

    let taken: Vec<_> = rt
        .observations()
        .invariant_breaks
        .iter()
        .map(|taken| (taken.broken.site, taken.unit, taken.in_answer))
        .collect();
    assert_eq!(
        taken,
        [
            ("test.before", Some(unit), false),
            ("dispatch.malformed_syscall", Some(unit), true),
            ("test.after", Some(unit), false),
        ]
    );
}
