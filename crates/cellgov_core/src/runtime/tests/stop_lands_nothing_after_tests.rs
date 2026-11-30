//! A run-stopping refusal is the run's last guest-visible event: a commit
//! that latches one dispatches no system call and advances no RSX work
//! after it, and no firing pass starts while the runtime holds one.

use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_lv1::{HypercallRefusal, HypercallRequest};
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, PageSize, Region,
    RegisterExpiry, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, GuestTicks, InstructionCost};
use cellgov_trace::{HostWriter, TraceReader, TraceRecord};

use crate::runtime::types::RuntimeMode;
use crate::runtime::{AddressSpaceId, Runtime, StepError, UnsettledHostWrite};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// A real address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;

/// The source of every DMA put, outside [`WINDOW`].
const SOURCE: u64 = 0x100;

/// A put destination outside [`WINDOW`], which every file settles.
const PLAIN: u64 = 0x3000;

/// The two out-parameters of `sys_time_get_current_time`, outside
/// [`WINDOW`].
const SEC_OUT: u64 = 0x2000;
const NSEC_OUT: u64 = 0x2008;

/// A byte no out-parameter write leaves in both words.
const SEED: u8 = 0xFF;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A rule that takes a store of 1 only: it makes the register word a known
/// 1 and records the generation of [`WINDOW`].
fn record(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// Settles no change that the record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// A traced runtime whose memory maps [`WINDOW`] and holds one register
/// file that settles no write into the recorded window. Both
/// out-parameters hold [`SEED`].
fn recorded() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.apply_commit(range(SOURCE, 8), &[0xAB; 8])
        .expect("the source lies in the region");
    mem.apply_commit(range(SEC_OUT, 16), &[SEED; 16])
        .expect("the out-parameters lie in the region");
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    mem.declare_registers_with_record(
        &[(WORD, RegisterWord::UNKNOWN)],
        1,
        record,
        Some(refuse as RegisterExpiry),
    )
    .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(
        store.drain_into(&mut mem),
        Ok(1),
        "the store records the window"
    );
    let mut rt = Runtime::new(mem, Budget::new(100), 100);
    rt.set_mode(RuntimeMode::FullTrace);
    rt
}

fn bytes_at(rt: &Runtime, addr: u64, len: u64) -> Vec<u8> {
    rt.memory()
        .read(range(addr, len))
        .expect("a mapped range")
        .to_vec()
}

fn syscall_entries(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| matches!(r, TraceRecord::SyscallEntered { .. }))
        .count()
}

/// Enqueues one 8-byte put from [`SOURCE`] to `to` and parks on it.
#[derive(Clone)]
struct PutWaiter {
    id: UnitId,
    to: u64,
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
            range(self.to, 8),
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

/// Calls `sys_time_get_current_time` with [`SEC_OUT`] and [`NSEC_OUT`],
/// and runs far past its budget, so its commit's tick passes every put's
/// completion.
#[derive(Clone)]
struct LateTimeCaller {
    id: UnitId,
}

impl ExecutionUnit for LateTimeCaller {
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
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let mut args = [0u64; 9];
        args[0] = cellgov_ps3_abi::lv2::syscall::TIME_GET_CURRENT_TIME;
        args[1] = SEC_OUT;
        args[2] = NSEC_OUT;
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(1000),
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            fault: None,
            syscall_args: Some(args),
        }
    }

    fn snapshot(&self) {}
}

#[test]
fn a_commit_whose_due_event_latches_an_unsettled_write_dispatches_no_system_call() {
    let mut rt = recorded();
    let issuer = rt.register_unit_with(|id| PutWaiter { id, to: INSIDE });
    let caller = rt.register_unit_with(|id| LateTimeCaller { id });
    let mut put = rt.step().expect("the put step");
    assert_eq!(put.unit, issuer);
    rt.commit_step(&mut put).expect("the put commits");
    let mut call = rt.step().expect("the call step");
    assert_eq!(call.unit, caller);
    rt.commit_step(&mut call).expect("the call commits");

    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::DmaCompletion,
            space: AddressSpaceId::BOOT,
            addr: INSIDE,
            register_file: WORD,
            owners: 1,
        })
    );
    assert_eq!(syscall_entries(&rt), 0);
    assert_eq!(bytes_at(&rt, SEC_OUT, 16), [SEED; 16]);
    assert!(rt.observations().lv2_effects.is_empty());
    assert!(rt.observations().host_writes.is_empty());
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
}

#[test]
fn a_due_put_does_not_land_while_the_hypervisor_holds_a_refusal() {
    let mut rt = recorded();
    let issuer = rt.register_unit_with(|id| PutWaiter { id, to: PLAIN });
    let mut put = rt.step().expect("the put step");
    assert_eq!(put.unit, issuer);
    rt.commit_step(&mut put).expect("the put commits");
    assert_eq!(rt.dma_queue.len(), 1, "the put waits for its completion");
    // Neither copy of lv1call.h lists 5.
    rt.hypervisor.dispatch(&HypercallRequest {
        unit: issuer,
        number: 5,
        inputs: [0; 8],
        pc: 0,
        lr: 0,
        thread: None,
        problem_state: false,
        tick: GuestTicks::ZERO,
    });
    assert_eq!(
        rt.hypervisor.refusal(),
        Some(HypercallRefusal::Unmodelled {
            number: 5,
            unit: issuer,
            pc: 0
        })
    );

    let (due, timer_due) = rt.fire_due_events(GuestTicks::new(10_000));

    assert_eq!((due.len(), timer_due.len()), (0, 0));
    assert_eq!(rt.dma_queue.len(), 1, "the put stays queued");
    assert_eq!(bytes_at(&rt, PLAIN, 8), [0; 8]);
    assert!(rt.observations().host_writes.is_empty());
}

/// Makes hypercall 5 with `sc 1`. Neither copy of lv1call.h lists 5.
#[derive(Clone)]
struct UnmodelledHypercaller {
    id: UnitId,
}

impl ExecutionUnit for UnmodelledHypercaller {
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
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        let mut args = [0u64; 9];
        args[0] = 5;
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost: InstructionCost::new(budget.raw()),
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(0x1000, 0, 1),
            fault: None,
            syscall_args: Some(args),
        }
    }

    fn snapshot(&self) {}
}

#[test]
fn a_commit_whose_hypercall_is_refused_completes_no_pending_flip() {
    let mut rt = recorded();
    let caller = rt.register_unit_with(|id| UnmodelledHypercaller { id });
    rt.rsx_flip_mut().request_flip(0);
    let mut call = rt.step().expect("the call step");
    assert_eq!(call.unit, caller);
    rt.commit_step(&mut call).expect("the call commits");

    assert!(
        matches!(
            rt.hypervisor.refusal(),
            Some(HypercallRefusal::Unmodelled { number: 5, .. })
        ),
        "the dispatch latches the refusal"
    );
    assert!(rt.rsx_flip().pending(), "the flip stays pending");
    assert_eq!(rt.step().err(), Some(StepError::HypercallRefused));
}
