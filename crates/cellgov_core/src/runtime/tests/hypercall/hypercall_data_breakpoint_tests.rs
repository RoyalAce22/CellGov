//! `set_dabr` gives the calling unit the DABR and the DABRX that the
//! hypervisor keeps for its thread.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::SET_DABR;
use cellgov_ps3_abi::lv1::dabr::{DABRX_HYP, DABRX_PRO};
use cellgov_time::{Budget, InstructionCost};

use crate::runtime::Runtime;

const SITE: &str = "dispatch.hypervisor_data_breakpoint_refused";

const DABR: u64 = 0x1_0005;

/// The breakpoints that the units got, in order, each with its thread.
type Given = Rc<RefCell<Vec<(u8, u64, u64)>>>;

/// A privileged unit on PPE thread `thread` that calls `set_dabr` with
/// each pair of `calls`, then finishes.
#[derive(Clone)]
struct Setter {
    id: UnitId,
    thread: u8,
    /// Whether the unit takes a breakpoint.
    takes: bool,
    calls: Vec<(u64, u64)>,
    given: Given,
}

impl ExecutionUnit for Setter {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.calls.is_empty() {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn ppe_thread(&self) -> Option<u8> {
        Some(self.thread)
    }
    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore {
            srr0: 0x204,
            srr1: 0,
        })
    }
    fn set_data_breakpoint(&mut self, dabr: u64, dabrx: u64) -> bool {
        self.given.borrow_mut().push((self.thread, dabr, dabrx));
        self.takes
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let (dabr, dabrx) = self.calls.remove(0);
        let mut args = [0; 9];
        (args[0], args[1], args[2]) = (SET_DABR, dabr, dabrx);
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(3),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x200, 0, 1),
            fault: None,
            syscall_args: Some(args),
        }
    }
    fn snapshot(&self) {}
}

/// Runs `calls` on thread 1 beside an idle thread 0. Returns the
/// breakpoints that the units got and the count of [`SITE`].
fn run(takes: bool, calls: &[(u64, u64)]) -> (Vec<(u8, u64, u64)>, u64) {
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(4), 100);
    rt.set_hypervisor_firmware("4.93");
    let given = Given::default();
    for (thread, calls) in [(0, Vec::new()), (1, calls.to_vec())] {
        let given = Rc::clone(&given);
        rt.register_unit_with(move |id| Setter {
            id,
            thread,
            takes,
            calls,
            given,
        });
    }
    for _ in calls {
        let mut step = rt.step().expect("a step");
        rt.commit_step(&mut step).expect("commit");
    }
    let given = given.borrow().clone();
    (given, rt.lv2_host().invariant_break_site_count(SITE))
}

/// A case: its name, whether the unit takes a breakpoint, the calls, the
/// breakpoints that the units got and the count of [`SITE`].
type Case = (
    &'static str,
    bool,
    &'static [(u64, u64)],
    &'static [(u8, u64, u64)],
    u64,
);

#[test]
fn set_dabr_gives_the_calling_thread_the_kept_values_and_records_a_unit_that_takes_none() {
    let cases: [Case; 4] = [
        ("a refused DABRX", true, &[(DABR, DABRX_HYP)], &[], 0),
        // The refused call gives the unit the accepted values again.
        (
            "a refused DABRX after an accepted call",
            true,
            &[(DABR, DABRX_PRO), (0, DABRX_HYP)],
            &[(1, DABR, DABRX_PRO), (1, DABR, DABRX_PRO)],
            0,
        ),
        (
            "a unit that takes no breakpoint",
            false,
            &[(DABR, DABRX_PRO)],
            &[(1, DABR, DABRX_PRO)],
            1,
        ),
        (
            "two accepted calls",
            true,
            &[(DABR, DABRX_PRO), (0, DABRX_PRO)],
            &[(1, DABR, DABRX_PRO), (1, 0, DABRX_PRO)],
            0,
        ),
    ];
    for (name, takes, calls, given, refused) in cases {
        assert_eq!(run(takes, calls), (given.to_vec(), refused), "{name}");
    }
}
