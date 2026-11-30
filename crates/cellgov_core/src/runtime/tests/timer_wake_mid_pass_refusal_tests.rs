//! A timer wake that latches a run-stopping refusal after an earlier wake
//! of the same tick fired: the fired wake stays fired, and only the wakes
//! after the refusing one go back to the queue.

use std::cell::Cell;
use std::rc::Rc;

use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{
    BoundaryRegisters, ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics,
    SaveRestore, UnitStatus, YieldReason,
};
use cellgov_lv1::HypercallRefusal;
use cellgov_lv2::PendingResponse;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::{
    CONFIGURE_IRQ_STATE_BITMAP, CONNECT_IRQ_PLUG_EXT, CONSTRUCT_EVENT_RECEIVE_PORT, PAUSE,
    SEND_EVENT_LOCALLY,
};
use cellgov_ps3_abi::lv1::interrupt::IRQ_MASK_OFFSET;
use cellgov_time::{Budget, GuestTicks, InstructionCost};

use crate::runtime::types::RuntimeMode;
use crate::runtime::{Runtime, StepError};
use crate::timer_queue::TimerWakeKind;

/// The real address of thread 1's interrupt state bitmap.
const BITMAP: u64 = 0x0036_9200;

/// The plug that connects the port to thread 1.
const PLUG: u64 = 9;

/// The bit of [`PLUG`] in the bitmap's status and mask doublewords.
const PLUG_BIT: u64 = 1 << 54;

/// The port id that the console gave thread 1's port call in the setup of
/// its record (`GAME_OS_PORT_CALLS`). The boot's first port call, on
/// thread 0, took id 3.
const PORT: u64 = 4;

/// The tick at which each wake of the test is due.
const TICK: GuestTicks = GuestTicks::new(5);

/// A unit that starts parked and never runs.
#[derive(Clone)]
struct Parked {
    id: UnitId,
    /// The PPE thread of the unit, or `None` for a unit that is not one.
    thread: Option<u8>,
    /// Whether the unit gives the SRR0 and SRR1 of its `sc`, which hold
    /// the saved MSR that lv1's return reads.
    saves: Rc<Cell<bool>>,
}

impl Parked {
    /// A parked unit on PPE thread `thread` that gives the SRR0 and SRR1
    /// of its `sc` while `saves` is set.
    fn on(id: UnitId, thread: Option<u8>, saves: &Rc<Cell<bool>>) -> Self {
        Self {
            id,
            thread,
            saves: Rc::clone(saves),
        }
    }
}

impl ExecutionUnit for Parked {
    type Snapshot = ();

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Blocked
    }

    fn ppe_thread(&self) -> Option<u8> {
        self.thread
    }

    fn boundary_registers(&self, _tick: GuestTicks, _time_base: u64) -> Option<BoundaryRegisters> {
        self.thread.map(|_| BoundaryRegisters {
            pc: 0,
            msr: 0,
            dec: 0,
        })
    }

    fn system_call_save_restore(&self) -> Option<SaveRestore> {
        self.saves.get().then_some(SaveRestore { srr0: 0, srr1: 0 })
    }

    fn run_until_yield(
        &mut self,
        _budget: Budget,
        _ctx: &ExecutionContext<'_>,
        _effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        unreachable!("a parked unit is never selected")
    }

    fn snapshot(&self) {}
}

/// The `sc` of the kernel's port call in the setup of a thread's record
/// [OFW-4.93 lv2_kernel a:0x8000000000007d8c].
const RECORD_SC: u64 = 0x8000_0000_0000_7d8c;

/// The `sc` of the kernel's event send
/// [OFW-4.93 lv2_kernel a:0x8000000000025a34].
const SEND_SC: u64 = 0x8000_0000_0002_5a34;

/// Runs the hypercall `number` with `inputs` from the `sc` at `pc` of
/// `unit`, and returns whether the run holds no refusal after it.
fn call(rt: &mut Runtime, unit: UnitId, pc: u64, number: u64, inputs: &[u64]) -> bool {
    let mut args = [0; 9];
    args[0] = number;
    args[1..=inputs.len()].copy_from_slice(inputs);
    let result = ExecutionStepResult {
        yield_reason: YieldReason::Syscall,
        consumed_cost: InstructionCost::new(1),
        local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(pc, 0, 1),
        fault: None,
        syscall_args: Some(args),
    };
    rt.dispatch_hypercall(&result, unit);
    rt.landed_refusal().is_none()
}

/// Makes `rt` a 4.93 runtime and pauses PPE thread 1 in mode 0. The plug
/// of thread 1 holds a pending event behind a mask that the test then opens.
///
/// When thread 1's unit then gives no saved MSR, lv1's return from the
/// pause raises an external interrupt that CellGov does not model.
fn paused_with_a_pending_event(rt: &mut Runtime, paused: UnitId, sender: UnitId) {
    rt.set_hypervisor_firmware("4.93");
    rt.hypervisor.hold_boot_objects_below(PORT);
    let setup = [
        (
            paused,
            SEND_SC,
            CONFIGURE_IRQ_STATE_BITMAP,
            &[1, 1, BITMAP][..],
        ),
        (paused, RECORD_SC, CONSTRUCT_EVENT_RECEIVE_PORT, &[]),
        (
            paused,
            SEND_SC,
            CONNECT_IRQ_PLUG_EXT,
            &[1, 1, PLUG, PORT, 0],
        ),
        (paused, SEND_SC, PAUSE, &[0]),
        (sender, SEND_SC, SEND_EVENT_LOCALLY, &[PORT]),
    ];
    for (unit, pc, number, inputs) in setup {
        assert!(call(rt, unit, pc, number, inputs), "hypercall {number}");
    }
    let mask = ByteRange::new(GuestAddr::new(BITMAP + IRQ_MASK_OFFSET), 8).expect("a range");
    rt.memory_mut()
        .apply_commit(mask, &PLUG_BIT.to_be_bytes())
        .expect("the mask lies in memory");
    assert_eq!(rt.landed_refusal(), None, "the setup latches no refusal");
}

#[test]
fn a_decrementer_wake_that_refuses_after_a_fired_sleep_restores_only_the_later_wakes() {
    let mut rt = Runtime::new(GuestMemory::new(0x0037_0000), Budget::new(4), 100);
    rt.set_mode(RuntimeMode::FullTrace);
    let saves = Rc::new(Cell::new(true));
    let fired_first = rt.register_unit_with(|id| Parked::on(id, None, &saves));
    let paused = rt.register_unit_with(|id| Parked::on(id, Some(1), &saves));
    let restored = [(); 2].map(|()| rt.register_unit_with(|id| Parked::on(id, None, &saves)));
    let sender = rt.register_unit_with(|id| Parked::on(id, Some(0), &saves));
    paused_with_a_pending_event(&mut rt, paused, sender);
    saves.set(false);
    for (unit, kind) in [
        (fired_first, TimerWakeKind::Sleep),
        (paused, TimerWakeKind::Decrementer),
        (restored[0], TimerWakeKind::Sleep),
        (restored[1], TimerWakeKind::Sleep),
    ] {
        assert_eq!(rt.timer_wakes.insert(TICK, unit, kind), None);
    }
    // A timer sleep parks with a pending return code of 0.
    for sleeper in [fired_first, restored[0], restored[1]] {
        let parked = rt
            .syscall_responses
            .insert(sleeper, PendingResponse::ReturnCode { code: 0 });
        assert_eq!(parked, None);
    }
    let mut only_restored = rt.timer_wakes.clone();
    assert!(only_restored.cancel(fired_first));
    assert!(only_restored.cancel(paused));
    rt.time = TICK;

    let fired = rt.fire_timer_wakes();

    assert_eq!(
        fired.iter().map(|wake| wake.unit).collect::<Vec<_>>(),
        [fired_first]
    );
    assert_eq!(rt.landed_refusal(), Some(StepError::HypercallRefused));
    assert!(
        matches!(
            rt.hypervisor().refusal(),
            Some(HypercallRefusal::UnmodelledInput { number: PAUSE, unit, .. }) if unit == paused
        ),
        "{:?}",
        rt.hypervisor().refusal()
    );
    assert_eq!(rt.timer_wakes.len(), 2);
    assert_eq!(rt.timer_wakes.peek_deadline(), Some(TICK));
    assert_eq!(rt.timer_wakes.sync_partial(), only_restored.sync_partial());
    let due = rt.timer_wakes.pop_due(TICK);
    assert_eq!(
        due.iter()
            .map(|wake| (wake.unit, wake.kind))
            .collect::<Vec<_>>(),
        restored.map(|unit| (unit, TimerWakeKind::Sleep))
    );
}
