//! Which execution-group field each process parameter comes from, and
//! which value the budget refusals and warnings name.

use std::cell::RefCell;

use cellgov_core::{default_budget_for_mode, RuntimeMode};
use cellgov_diag::{Event, Level, Place, Record, Value};
use cellgov_time::Budget;

use super::{resolve_boot_params, BootParams, ParamsError};
use crate::prepare::ExecutionOptions;
use crate::{BootError, BootSink};

#[derive(Default)]
struct WarnLog(RefCell<Vec<Event>>);

impl BootSink for WarnLog {
    fn record(&self, stream: crate::Stream, record: &Record) {
        assert_eq!(stream, crate::Stream::Warnings);
        assert_eq!((record.level, record.at), (Level::Warn, Place::START));
        self.0.borrow_mut().push(record.event.clone());
    }
    fn guest_text(&self, _stream: crate::GuestStream, _bytes: &[u8]) {}
}

fn execution(max_steps: usize, budget: Option<u64>) -> ExecutionOptions<'static> {
    ExecutionOptions {
        runtime_max_steps: max_steps,
        budget_override: budget.map(Budget::new),
        strict_reserved: false,
        capture_state_trace: false,
        guest_args: &[],
        patch_bytes: &[],
        engine: Default::default(),
    }
}

/// An empty image carries no `sys_proc_param` and no TLS segment, so
/// everything the result holds comes from the execution group.
fn resolve(opts: ExecutionOptions<'_>) -> (Result<BootParams, BootError>, Vec<Event>) {
    let log = WarnLog::default();
    let result = resolve_boot_params(&opts, &log, &[]);
    (result, log.0.into_inner())
}

fn names(events: &[Event]) -> Vec<&str> {
    events.iter().map(|event| event.name).collect()
}

#[test]
fn a_budget_override_replaces_the_mode_default() {
    let (result, warnings) = resolve(execution(40, Some(4)));
    let params = result.expect("40 instructions is ten whole budgets");
    assert_eq!(params.step_budget, Budget::new(4));
    assert_eq!(params.adjusted_max_steps, 10);
    assert_eq!(params.mode, RuntimeMode::FaultDriven);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn an_absent_override_takes_the_mode_default() {
    let default = default_budget_for_mode(RuntimeMode::FaultDriven);
    let (result, warnings) = resolve(execution(default.raw() as usize, None));
    let params = result.expect("one whole budget");
    assert_eq!(params.step_budget, default);
    assert_eq!(params.adjusted_max_steps, 1);
    assert!(warnings.is_empty(), "{warnings:?}");
}

#[test]
fn a_zero_budget_is_raised_to_one_and_witnessed() {
    let (result, warnings) = resolve(execution(8, Some(0)));
    let params = result.expect("a raised budget of 1 divides every cap");
    assert_eq!(params.step_budget, Budget::new(1));
    assert_eq!(params.adjusted_max_steps, 8);
    assert_eq!(names(&warnings), ["budget_raised"]);
}

fn refusal(result: Result<BootParams, BootError>) -> ParamsError {
    match result {
        Err(BootError::Params(e)) => e,
        Err(other) => panic!("wrong refusal: {other}"),
        Ok(_) => panic!("a cap below one budget must be refused"),
    }
}

#[test]
fn a_step_cap_below_one_budget_is_refused_naming_both() {
    let (result, _) = resolve(execution(15, Some(16)));
    let refused = refusal(result);
    assert_eq!(
        refused,
        ParamsError::MaxStepsBelowBudget {
            max_steps: 15,
            budget: 16
        }
    );
    // The cap can come from a title manifest, so the text names no flag.
    assert_eq!(refused.to_string(), "max_steps 15 is below the budget 16");
}

#[test]
fn a_refusal_after_a_raised_budget_names_the_raised_value() {
    // The cap is measured against the budget the run will actually
    // use, so a raise from 0 has to reach the refusal too.
    let (result, _) = resolve(execution(0, Some(0)));
    assert_eq!(
        refusal(result),
        ParamsError::MaxStepsBelowBudget {
            max_steps: 0,
            budget: 1
        }
    );
}

#[test]
fn a_cap_that_is_not_a_multiple_of_the_budget_reports_the_reachable_one() {
    let (result, warnings) = resolve(execution(100, Some(16)));
    let params = result.expect("100 instructions covers six whole budgets");
    assert_eq!(params.adjusted_max_steps, 6);
    assert_eq!(names(&warnings), ["step_cap_rounded"]);
    for (field, value) in [("asked", 100), ("cap", 96)] {
        let given = warnings[0].field(field);
        assert_eq!(given, Some(&Value::Unsigned(value)), "{field}");
    }
}

#[test]
fn capture_state_trace_selects_the_determinism_check_mode() {
    let mut opts = execution(0, None);
    opts.capture_state_trace = true;
    let default = default_budget_for_mode(RuntimeMode::DeterminismCheck);
    opts.runtime_max_steps = default.raw() as usize;
    let (result, _) = resolve(opts);
    let params = result.expect("one whole budget");
    assert_eq!(params.mode, RuntimeMode::DeterminismCheck);
    assert_eq!(params.step_budget, default);
}

#[test]
fn a_declaration_the_kernel_does_not_adopt_is_witnessed() {
    let log = WarnLog::default();
    assert_eq!(super::resolve_primary_prio(Some(-1), &log), 1001);
    let warnings = log.0.borrow();
    assert_eq!(names(&warnings), ["primary_prio_not_adopted"]);
    assert_eq!(
        cellgov_log::message(&warnings[0]),
        "primary_prio: 1001 (declared: -1, range: 0..3072)"
    );

    let log = WarnLog::default();
    let size = super::resolve_primary_stacksize(Some(0x800), &log);
    assert_eq!(
        size,
        cellgov_ps3_abi::hw::address_space::PS3_PRIMARY_STACK_SIZE_DEFAULT
    );
    let warnings = log.0.borrow();
    assert_eq!(names(&warnings), ["primary_stack_not_adopted"]);
    assert_eq!(warnings[0].field("declared"), Some(&Value::Unsigned(0x800)));
}

#[test]
fn an_adopted_stack_size_passes_without_a_warning() {
    let log = WarnLog::default();
    assert_eq!(super::resolve_primary_stacksize(Some(0x9000), &log), 0x9000);
    assert!(log.0.borrow().is_empty());
}
