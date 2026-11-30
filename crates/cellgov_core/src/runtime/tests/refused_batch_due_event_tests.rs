//! A commit whose batch the pipeline refuses fires no due event: a DMA
//! put due by the commit's tick stays queued.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory, PageSize, Region};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::commit::CommitError;
use crate::runtime::Runtime;

/// The end of the one region; a write here is outside every region.
const REGION_END: u64 = 0x4000;

/// The source of the put.
const SOURCE: u64 = 0x100;

/// The destination of the put.
const DESTINATION: u64 = 0x3000;

/// A write address inside the region that the put does not touch.
const INSIDE: u64 = 0x2000;

/// The two out-parameters of `sys_time_get_current_time`, inside the
/// region and apart from the put and [`INSIDE`].
const TIME_OUT: u64 = 0x2100;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A runtime with one region whose put source holds 0xAB bytes.
fn runtime() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(
        0,
        REGION_END as usize,
        "main",
        PageSize::Page4K,
    )])
    .expect("one region");
    mem.apply_commit(range(SOURCE, 8), &[0xAB; 8])
        .expect("the source lies in the region");
    Runtime::new(mem, Budget::new(100), 100)
}

/// Enqueues one 8-byte put from [`SOURCE`] to [`DESTINATION`] and parks
/// on it.
#[derive(Clone)]
struct PutWaiter {
    id: UnitId,
}

impl ExecutionUnit for PutWaiter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let request = DmaRequest::new(
            DmaDirection::Put,
            range(SOURCE, 8),
            range(DESTINATION, 8),
            self.id,
        )
        .expect("a put between two mapped, disjoint ranges");
        effects.push(Effect::DmaEnqueue {
            request,
            payload: None,
        });
        ExecutionStepResult {
            yield_reason: YieldReason::DmaWait,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::empty(),
            fault: None,
            syscall_args: None,
        }
    }

    fn snapshot(&self) {}
}

/// Writes 4 bytes at `to` and runs far past its budget, so its commit's
/// tick passes the put's completion. When `call` is set, the step also
/// calls `sys_time_get_current_time`.
#[derive(Clone)]
struct LateWriter {
    id: UnitId,
    to: u64,
    call: bool,
}

impl ExecutionUnit for LateWriter {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        effects.push(Effect::shared_write(
            range(self.to, 4),
            WritePayload::new(vec![7; 4]),
            self.id,
            GuestTicks::ZERO,
        ));
        let mut args = [0u64; 9];
        args[0] = cellgov_ps3_abi::lv2::syscall::TIME_GET_CURRENT_TIME;
        args[1] = TIME_OUT;
        args[2] = TIME_OUT + 8;
        ExecutionStepResult {
            yield_reason: if self.call {
                YieldReason::Syscall
            } else {
                YieldReason::BudgetExhausted
            },
            consumed_cost: InstructionCost::new(1000),
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            fault: None,
            syscall_args: self.call.then_some(args),
        }
    }

    fn snapshot(&self) {}
}

/// Commits the put, then the late write at `to`, and returns the late
/// commit's result.
fn put_then_late_write(rt: &mut Runtime, to: u64) -> Result<(), CommitError> {
    put_then_late_step(rt, to, false)
}

/// [`put_then_late_write`], where `call` says whether the late step also
/// calls `sys_time_get_current_time`.
fn put_then_late_step(rt: &mut Runtime, to: u64, call: bool) -> Result<(), CommitError> {
    let issuer = rt.register_unit_with(|id| PutWaiter { id });
    let writer = rt.register_unit_with(|id| LateWriter { id, to, call });
    let mut put = rt.step().expect("the put step");
    assert_eq!(put.unit, issuer);
    rt.commit_step(&mut put).expect("the put commits");
    assert_eq!(rt.dma_queue.len(), 1, "the put waits for its completion");
    let mut late = rt.step().expect("the late step");
    assert_eq!(late.unit, writer);
    rt.commit_step(&mut late).map(|_| ())
}

fn destination_bytes(rt: &Runtime) -> Vec<u8> {
    rt.memory()
        .read(range(DESTINATION, 8))
        .expect("mapped")
        .to_vec()
}

#[test]
fn a_refused_batch_lands_no_put_due_by_its_tick() {
    let mut rt = runtime();

    let refused = put_then_late_write(&mut rt, REGION_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(rt.dma_queue.len(), 1);
    assert_eq!(destination_bytes(&rt), [0; 8]);
}

#[test]
fn a_committed_batch_lands_the_put_due_by_its_tick() {
    let mut rt = runtime();

    put_then_late_write(&mut rt, INSIDE).expect("the late batch commits");

    assert_eq!(rt.dma_queue.len(), 0);
    assert_eq!(destination_bytes(&rt), [0xAB; 8]);
}

#[test]
fn a_refused_batch_with_a_system_call_lands_no_put_due_by_its_tick() {
    let mut rt = runtime();

    let refused = put_then_late_step(&mut rt, REGION_END, true);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(rt.dma_queue.len(), 1);
    assert_eq!(destination_bytes(&rt), [0; 8]);
}

#[test]
fn a_committed_batch_with_a_system_call_lands_the_put_due_by_its_tick() {
    let mut rt = runtime();

    put_then_late_step(&mut rt, INSIDE, true).expect("the late batch commits");

    assert_eq!(rt.dma_queue.len(), 0);
    assert_eq!(destination_bytes(&rt), [0xAB; 8]);
}

#[test]
fn a_committed_step_lands_a_put_that_falls_due_before_the_lowest_runnable_clock() {
    let mut rt = runtime();
    let busy = rt.register_unit_with(|id| LateWriter {
        id,
        to: INSIDE,
        call: false,
    });
    let issuer = rt.register_unit_with(|id| PutWaiter { id });
    let mut first = rt.step().expect("the busy step");
    assert_eq!(first.unit, busy);
    rt.commit_step(&mut first).expect("the busy step commits");
    let mut put = rt.step().expect("the put step");
    assert_eq!(put.unit, issuer);

    rt.commit_step(&mut put).expect("the put step commits");

    assert_eq!(rt.dma_queue.len(), 0);
    assert_eq!(destination_bytes(&rt), [0xAB; 8]);
}
