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

use crate::runtime::{CallNumber, Runtime};

const SITE: &str = "dispatch.hypervisor_return_ctr_unknown";

/// get_logical_partition_id, which answers at every firmware.
const TABLE_NUMBER: u64 = 74;

const PAST_THE_TABLE: u64 = 256;

type Received = Rc<RefCell<Option<Vec<(u8, u64)>>>>;
type Break = (&'static str, Option<CallNumber>, String, usize);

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
        ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(1))
    }
    fn snapshot(&self) {}
}

/// The CTR that the live 4.93 table gives hypercall 74, from the console
/// capture of that table.
const TABLE_74_CTR: u64 = 0x2E_BD38;

/// Runs hypercall `number` on a hypervisor for `firmware`. Returns the
/// CTR value the caller's next step got, if any, and the first invariant break
/// as its site, its call, its details and the number of breaks.
fn run(firmware: &str, number: u64) -> (Option<u64>, Option<Break>) {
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
    let first = rt.lv2_host().observability().first_invariant_break();
    let first = first.map(|first| {
        let broken = first.broken;
        (broken.site, broken.call, broken.details, first.count)
    });
    (ctr, first)
}

#[test]
fn a_table_return_at_a_firmware_with_no_live_table_records_the_site_and_writes_no_ctr() {
    let call = CallNumber::Hypercall(TABLE_NUMBER);
    // The log puts the name of the call before the details.
    let details = "from UnitId(0) returns an unknown CTR; the caller keeps its CTR, and keeps a \
                   negative decrementer that lv1 may set to 0"
        .to_owned();
    let expected = (None, Some((SITE, Some(call), details, 1)));
    assert_eq!(run("3.70", TABLE_NUMBER), expected);
}

#[test]
fn a_4_93_table_return_writes_the_table_ctr_and_records_nothing() {
    assert_eq!(run("4.93", TABLE_NUMBER), (Some(TABLE_74_CTR), None));
}

#[test]
fn a_past_the_table_return_keeps_ctr_and_records_nothing() {
    assert_eq!(run("3.70", PAST_THE_TABLE), (None, None));
}
