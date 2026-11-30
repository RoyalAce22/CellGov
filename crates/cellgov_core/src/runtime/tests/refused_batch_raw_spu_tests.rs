//! A commit whose batch the pipeline refuses, or that runs while the
//! runtime holds a refusal, latches no interrupt of the Raw SPU that
//! stepped. The interrupt stays pending in the unit.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, FakeIsaUnit, LocalDiagnostics,
    ProblemStateError, StopRegisters, UnitStatus, YieldReason,
};
use cellgov_lv1::HypercallRequest;
use cellgov_lv2::Lv2Request;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv2::spu::raw_spu::{CLASS_APPLICATION, INT_STAT_MAILBOX};
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::commit::CommitError;
use crate::runtime::{Runtime, StepError};

/// The end of the setup's memory; a write here is outside it.
const MEMORY_END: u64 = 0x1000;
/// A write address inside the setup's memory that no setup word uses.
const INSIDE: u64 = 0x800;
const ID_PTR: u32 = 0x100;
const STAT_PTR: u32 = 0x200;

/// A Raw SPU stand-in that wrote its interrupt mailbox in the step that
/// the commit closes.
#[derive(Clone)]
struct InterruptUnit {
    inner: FakeIsaUnit,
    interrupt: bool,
}

impl ExecutionUnit for InterruptUnit {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.inner.unit_id()
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.inner.run_until_yield(budget, ctx, effects)
    }

    fn snapshot(&self) {}

    fn stop_registers(&self) -> Option<StopRegisters> {
        Some(StopRegisters { status: 0, npc: 0 })
    }

    fn request_stop(&mut self, _waiting: bool) -> Result<(), ProblemStateError> {
        Ok(())
    }

    fn connect_out_intr_mbox(&mut self) -> Result<(), ProblemStateError> {
        Ok(())
    }

    fn take_out_intr_mbox_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.interrupt)
    }
}

fn word_at(rt: &Runtime, addr: u32) -> u32 {
    let mem = rt.memory().as_bytes();
    let a = addr as usize;
    u32::from_be_bytes(mem[a..a + 4].try_into().expect("a word"))
}

/// A runtime with one Raw SPU whose unit holds a pending interrupt
/// mailbox interrupt. Returns the runtime, the PPU caller, the Raw SPU id
/// and its unit.
fn created() -> (Runtime, UnitId, u32, UnitId) {
    let mut rt = Runtime::new(GuestMemory::new(MEMORY_END as usize), Budget::new(1), 10);
    rt.set_spu_factory(|id, _| {
        Ok(Box::new(InterruptUnit {
            inner: FakeIsaUnit::new(id, vec![]),
            interrupt: true,
        }))
    });
    let caller = rt.register_unit_with(|id| FakeIsaUnit::new(id, vec![]));
    rt.lv2_host_mut().seed_primary_ppu_thread(
        caller,
        cellgov_lv2::ppu_thread::PpuThreadAttrs {
            entry: 0x100,
            arg: 0,
            stack_base: 0xD000_0000,
            stack_size: 0x1000,
            priority: 1000,
            tls_base: 0,
        },
    );
    rt.dispatch_lv2_request(
        Lv2Request::SpuInitialize {
            max_usable_spu: 6,
            max_raw_spu: 1,
        },
        caller,
    );
    assert_eq!(rt.registry.drain_syscall_return(caller), Some(0));
    rt.dispatch_lv2_request(
        Lv2Request::RawSpuCreate {
            id_ptr: ID_PTR,
            attr_ptr: 0,
        },
        caller,
    );
    assert_eq!(rt.registry.drain_syscall_return(caller), Some(0));
    let id = word_at(&rt, ID_PTR);
    let spu = rt.lv2_host().raw_spu_unit(id).expect("the Raw SPU's unit");
    (rt, caller, id, spu)
}

/// The Raw SPU's commit of one 4-byte write at `to`.
fn commit_spu_write(rt: &mut Runtime, spu: UnitId, to: u64) -> Result<(), CommitError> {
    rt.last_scheduled_unit = Some(spu);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::BudgetExhausted,
        consumed_cost: InstructionCost::ONE,
        local_diagnostics: LocalDiagnostics::empty(),
        fault: None,
        syscall_args: None,
    };
    let write = Effect::shared_write(
        ByteRange::new(GuestAddr::new(to), 4).expect("a test range"),
        WritePayload::new(vec![7; 4]),
        spu,
        GuestTicks::ZERO,
    );
    rt.commit_unchecked(&result, &[write]).map(|_| ())
}

/// The class 2 interrupt status of Raw SPU `id`, as
/// `sys_raw_spu_get_int_stat` reads it.
fn class_2_stat(rt: &mut Runtime, caller: UnitId, id: u32) -> u64 {
    rt.dispatch_lv2_request(
        Lv2Request::RawSpuGetIntStat {
            id,
            class: CLASS_APPLICATION,
            stat_ptr: STAT_PTR,
        },
        caller,
    );
    assert_eq!(rt.registry.drain_syscall_return(caller), Some(0));
    let mem = rt.memory().as_bytes();
    let a = STAT_PTR as usize;
    u64::from_be_bytes(mem[a..a + 8].try_into().expect("a doubleword"))
}

#[test]
fn a_refused_batch_latches_no_mailbox_interrupt_of_the_raw_spu() {
    let (mut rt, caller, id, spu) = created();

    let refused = commit_spu_write(&mut rt, spu, MEMORY_END);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 0 }));
    assert_eq!(class_2_stat(&mut rt, caller, id) & INT_STAT_MAILBOX, 0);
}

#[test]
fn a_committed_batch_latches_the_mailbox_interrupt_of_the_raw_spu() {
    let (mut rt, caller, id, spu) = created();

    commit_spu_write(&mut rt, spu, INSIDE).expect("the batch commits");

    assert_eq!(
        class_2_stat(&mut rt, caller, id) & INT_STAT_MAILBOX,
        INT_STAT_MAILBOX
    );
}

#[test]
fn a_refused_batch_leaves_the_interrupt_pending_in_the_unit() {
    let (mut rt, _, _, spu) = created();

    commit_spu_write(&mut rt, spu, MEMORY_END).expect_err("the batch is refused");

    let unit = rt.registry.get_mut(spu).expect("the Raw SPU's unit");
    assert!(unit.take_out_intr_mbox_interrupt());
}

#[test]
fn a_batch_that_lands_while_a_refusal_is_held_latches_no_mailbox_interrupt() {
    let (mut rt, caller, id, spu) = created();
    // Neither copy of lv1call.h lists 5, so the hypervisor refuses it.
    rt.hypervisor.dispatch(&HypercallRequest {
        unit: caller,
        number: 5,
        inputs: [0; 8],
        pc: 0,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: GuestTicks::ZERO,
    });
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));

    commit_spu_write(&mut rt, spu, INSIDE).expect("the batch commits");

    assert_eq!(class_2_stat(&mut rt, caller, id) & INT_STAT_MAILBOX, 0);
    let unit = rt.registry.get_mut(spu).expect("the Raw SPU's unit");
    assert!(
        unit.take_out_intr_mbox_interrupt(),
        "the interrupt stays pending"
    );
}
