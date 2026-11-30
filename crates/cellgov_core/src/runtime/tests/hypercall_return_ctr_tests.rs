//! A table return whose CTR CellGov does not know leaves the caller's
//! CTR and records the named site, and the run goes on.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, SaveRestore,
    UnitStatus, YieldReason, CTR_WRITE,
};
use cellgov_mem::GuestMemory;
use cellgov_time::{Budget, InstructionCost};

use crate::runtime::Runtime;

/// The site the runtime records a return with an unknown CTR at.
const SITE: &str = "dispatch.hypervisor_return_ctr_unknown";

/// get_logical_partition_id, which answers at every firmware.
const TABLE_NUMBER: u64 = 74;

/// A number past the end of the 256-entry table.
const PAST_THE_TABLE: u64 = 256;

/// The register writes the caller's step after the hypercall received.
type Received = Rc<RefCell<Option<Vec<(u8, u64)>>>>;

/// A privileged unit that yields one hypercall, then records the
/// register writes its next step receives and finishes.
#[derive(Clone)]
struct Caller {
    id: UnitId,
    number: u64,
    steps: u32,
    received: Received,
}

impl ExecutionUnit for Caller {
    type Snapshot = ();
    fn unit_id(&self) -> UnitId {
        self.id
    }
    fn status(&self) -> UnitStatus {
        if self.steps >= 2 {
            UnitStatus::Finished
        } else {
            UnitStatus::Runnable
        }
    }
    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        Some(SaveRestore {
            srr0: 0x204,
            srr1: 0x8000_0000_0000_0000,
        })
    }
    fn run_until_yield(
        &mut self,
        _budget: Budget,
        ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.steps += 1;
        if self.steps == 1 {
            let mut args = [0; 9];
            args[0] = self.number;
            return ExecutionStepResult {
                yield_reason: YieldReason::Syscall,
                consumed_cost: InstructionCost::new(3),
                local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x200, 0, 1),
                fault: None,
                syscall_args: Some(args),
            };
        }
        *self.received.borrow_mut() = Some(ctx.register_writes().to_vec());
        ExecutionStepResult {
            yield_reason: YieldReason::Finished,
            consumed_cost: InstructionCost::new(1),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }
    fn snapshot(&self) {}
}

/// The CTR that the live 4.93 table gives hypercall 74, from the console
/// capture of that table.
const TABLE_74_CTR: u64 = 0x2E_BD38;

/// Runs hypercall `number` on a hypervisor for `firmware`. Returns the
/// CTR value the caller's next step got, if any, and the count of
/// [`SITE`].
fn run(firmware: &str, number: u64) -> (Option<u64>, u64) {
    let mut rt = Runtime::new(GuestMemory::new(0x1000), Budget::new(4), 100);
    rt.set_hypervisor_firmware(firmware);
    let received: Received = Rc::new(RefCell::new(None));
    let seen = Rc::clone(&received);
    rt.register_unit_with(move |id| Caller {
        id,
        number,
        steps: 0,
        received: seen,
    });
    for _ in 0..2 {
        let mut step = rt.step().expect("a step");
        rt.commit_step(&mut step).expect("commit");
    }
    let writes = received
        .borrow()
        .clone()
        .expect("the caller's second step ran");
    let ctr = writes
        .iter()
        .find(|&&(reg, _)| reg == CTR_WRITE)
        .map(|&(_, value)| value);
    (ctr, rt.lv2_host().invariant_break_site_count(SITE))
}

#[test]
fn a_table_return_at_a_firmware_with_no_live_table_records_the_site_and_writes_no_ctr() {
    assert_eq!(run("3.70", TABLE_NUMBER), (None, 1));
}

#[test]
fn a_4_93_table_return_writes_the_table_ctr_and_records_nothing() {
    assert_eq!(run("4.93", TABLE_NUMBER), (Some(TABLE_74_CTR), 0));
}

#[test]
fn a_past_the_table_return_keeps_ctr_and_records_nothing() {
    assert_eq!(run("3.70", PAST_THE_TABLE), (None, 0));
}
