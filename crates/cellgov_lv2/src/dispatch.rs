//! [`Lv2Dispatch`] packets tell the runtime how to complete an LV2 syscall.
//! The caller's `UnitId` identifies the source implicitly. Packets identify
//! affected peer units by ID. Group termination looks up joiners by group ID.

use std::collections::BTreeMap;

use cellgov_diag::{Gap, Outcome, System};
use cellgov_effects::Effect;
use cellgov_event::UnitId;

use crate::sync_primitives::EventPayload;

/// The gap of a `sys_tty_write` whose buffer LV2 cannot read, so the TTY log
/// gets no text.
pub const UNREADABLE_TTY_TEXT: Gap =
    Gap::not_modelled(System::Lv2, "the text of a TTY write").when("its buffer is not readable");

/// How the runtime should complete a dispatched syscall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lv2Dispatch {
    /// Commit `effects` before writing `code` to r3.
    /// The runtime commits `effects` for every return code.
    /// On error, supply only effects that the syscall requires, such as the zero byte count from `sys_fs_write`.
    Immediate {
        /// Return code written to r3 (0 = `CELL_OK`).
        code: u64,
        /// Effects committed before the return code is written.
        effects: Vec<Effect>,
    },
    /// Construct and register SPUs for a thread group; `code` -> r3.
    RegisterSpu {
        /// Per-slot SPU init state, keyed by slot index for stable order.
        inits: BTreeMap<u32, SpuInitState>,
        /// Effects committed alongside the registration.
        effects: Vec<Effect>,
        /// Return code written to the caller's r3.
        code: u64,
    },
    /// Park the caller and defer `pending` until wake.
    ///
    /// For a synchronization wait, the producer records the waiter before it emits this packet.
    /// If a wait releases another unit, use [`Self::BlockAndWake`].
    /// The runtime commits `effects` and saves `pending` before it parks the caller.
    /// See [`Lv2BlockReason`] for the supported waits.
    Block {
        /// Why the caller is being parked.
        reason: Lv2BlockReason,
        /// Wake-time response applied when the caller resumes.
        pending: PendingResponse,
        /// Effects committed at park time.
        effects: Vec<Effect>,
    },
    /// Finish the source of `sys_ppu_thread_exit` and wake its joiners.
    ///
    /// The runtime resolves [`PendingResponse::PpuThreadJoin`] for each joiner.
    /// The source's r3 keeps its value.
    ///
    /// CellGov gives one waiter from each nonempty kernel lwmutex queue a
    /// grant in lwmutex ID order. This transfer is CellGov's own choice.
    /// The runtime resolves [`PendingResponse::LwMutexWake`] for each inheritor.
    PpuThreadExit {
        /// Exit value delivered to joiners (u64 BE at `status_out_ptr`).
        exit_value: u64,
        /// Joiners woken by the exit.
        woken_unit_ids: Vec<UnitId>,
        /// Peers parked on lwmutexes whose ownership transferred at exit.
        lwmutex_inheritors: Vec<UnitId>,
        /// Effects committed at exit.
        effects: Vec<Effect>,
    },
    /// Return to the source and resolve each woken unit's response.
    ///
    /// The runtime processes the packet in this order:
    ///
    /// 1. Commit `effects`.
    /// 2. Write `code` to the source's r3.
    /// 3. Apply `response_updates` to the pending response table.
    /// 4. Resolve each woken unit's pending response, then make that unit runnable.
    ///
    /// # Invariants
    ///
    /// Each update targets a unit in `woken_unit_ids` or a unit that stays parked
    /// with a staged response.
    /// The update tag must match the staged tag, with two exceptions:
    ///
    /// - [`PendingResponse::ReturnCode`] can replace any variant for cancellation or timeout.
    /// - [`PendingResponse::EventFlagCancelWake`] can replace [`PendingResponse::EventFlagWake`].
    WakeAndReturn {
        /// Return code written to the source's r3.
        code: u64,
        /// Units whose pending responses resolve.
        woken_unit_ids: Vec<UnitId>,
        /// Per-waiter overrides applied to the pending response table.
        response_updates: Vec<(UnitId, PendingResponse)>,
        /// Effects committed alongside the wake.
        effects: Vec<Effect>,
    },
    /// Park the source and wake other units in the same dispatch.
    ///
    /// The runtime resolves the source's `pending` response when it wakes.
    /// See [`Self::WakeAndReturn`] for the wake and response update invariants.
    BlockAndWake {
        /// Why the source is being parked.
        reason: Lv2BlockReason,
        /// Wake-time response applied to the source.
        pending: PendingResponse,
        /// Units whose pending responses resolve in the same step.
        woken_unit_ids: Vec<UnitId>,
        /// Per-waiter pending-response overrides.
        response_updates: Vec<(UnitId, PendingResponse)>,
        /// Effects committed alongside the block-and-wake.
        effects: Vec<Effect>,
    },
    /// Launch a child from the process entry and image that the host supplies.
    ///
    /// The runtime creates the child's address space, loads the image and registers its primary thread.
    /// It writes the child PID as a big-endian `u32` in the caller's address space.
    /// If the load fails, the runtime removes the child's process entry.
    ProcessSpawn {
        /// Minted child pid, already entered in the process table.
        pid: u32,
        /// Guest address (caller's space) for the pid writeback.
        pid_out_ptr: u32,
        /// Primary thread priority from the request.
        prio: i32,
        /// Child SELF path (`argv[0]` of the marshalled block).
        path: Vec<u8>,
        /// Resolved image bytes for the spawn loader.
        elf_bytes: Vec<u8>,
        /// Effects committed at spawn time.
        effects: Vec<Effect>,
    },
    /// `sys_process_exit` from a unit bound to a child process:
    /// finish that process's units only; the run continues.
    ProcessExitChild {
        /// Exiting child pid.
        pid: u32,
        /// Exit status recorded in the process table.
        code: i32,
        /// Effects committed at exit.
        effects: Vec<Effect>,
    },
    /// Create a PPU thread from an OPD that the host reads from committed memory.
    ///
    /// If the OPD address is invalid, the host returns [`Self::Immediate`] with `CELL_EFAULT`.
    PpuThreadCreate {
        /// Guest address to receive the minted thread id (u64 BE).
        id_ptr: u32,
        /// PPC64 register seed for the child thread.
        init: PpuThreadInitState,
        /// Child stack base address.
        stack_base: u64,
        /// Child stack size in bytes.
        stack_size: u64,
        /// Child scheduling priority.
        priority: u32,
        /// Whether a join may collect the child (the JOINABLE flag).
        joinable: bool,
        /// Effects committed at create time.
        effects: Vec<Effect>,
    },
    /// `sys_ppu_thread_start`: the host marked the thread started. The
    /// runtime releases `unit`, which `PpuThreadCreate` registered
    /// held, then writes 0 to the source's r3.
    PpuThreadStart {
        /// The started thread's unit.
        unit: UnitId,
    },
    /// `sys_spu_thread_group_terminate`: the host already finished
    /// group `group_id`.
    ///
    /// The runtime then does these steps:
    ///
    /// 1. It finishes each of `finished_units`.
    /// 2. It wakes the group's joiners.
    /// 3. It writes 0 to the source's r3.
    SpuGroupTerminate {
        /// The terminated group.
        group_id: u32,
        /// The group's SPU units that were not finished at the terminate.
        finished_units: Vec<UnitId>,
    },
    /// Hold or release the group's SPU units according to `suspended`.
    /// The runtime then writes zero to the source's r3.
    SpuGroupSuspension {
        /// The group's SPU units that have not finished.
        units: Vec<UnitId>,
        /// `true` to hold the units, `false` to release them.
        suspended: bool,
    },
    /// `sys_raw_spu_create`: the host chose the id `id`.
    ///
    /// The runtime then does these steps:
    ///
    /// 1. It registers a stopped SPU unit with an empty local store.
    /// 2. It enters the unit as Raw SPU `id` with
    ///    `Lv2Host::record_raw_spu`.
    /// 3. It maps the Raw SPU's problem-state window in the source's
    ///    address space.
    /// 4. It commits `effects`, the id write, and writes 0 to the
    ///    source's r3.
    RawSpuCreate {
        /// The new Raw SPU's id.
        id: u32,
        /// Effects the runtime commits once it registers the unit.
        effects: Vec<Effect>,
    },
    /// `sys_raw_spu_destroy`: the host already removed the Raw SPU. The
    /// runtime unmaps its window, finishes `unit`, then writes 0 to the
    /// source's r3.
    RawSpuDestroy {
        /// The destroyed Raw SPU's id.
        id: u32,
        /// The destroyed Raw SPU's unit.
        unit: UnitId,
    },
    /// `sys_raw_spu_read_puint_mb`: the host checked the id and that
    /// `value_ptr` takes a 32-bit word.
    ///
    /// The runtime then does these steps:
    ///
    /// 1. It takes the message from `unit`'s outbound interrupt mailbox,
    ///    if it holds one, into the Raw SPU's PU interrupt mailbox
    ///    register with `Lv2Host::load_raw_spu_puint_mb`.
    /// 2. It writes the register's word at `value_ptr` and 0 to the
    ///    source's r3.
    RawSpuReadPuintMb {
        /// The Raw SPU's id.
        id: u32,
        /// The Raw SPU's unit.
        unit: UnitId,
        /// Where the word goes, in the source's address space.
        value_ptr: u32,
    },
    /// Extend [`Self::Immediate`] with register writes.
    /// See [`event_registers`] for the event queue receive ABI.
    ImmediateRegisters {
        /// Return code written to r3 (0 = `CELL_OK`).
        code: u64,
        /// Effects committed before the return code is written.
        effects: Vec<Effect>,
        /// GPR writes applied with the return code.
        registers: Vec<(u8, u64)>,
    },
}

impl Lv2Dispatch {
    /// [`Lv2Dispatch::Immediate`] with no effects, for error returns.
    pub fn immediate(code: u64) -> Self {
        Self::Immediate {
            code,
            effects: vec![],
        }
    }
}

/// How the host answers one system call: the packet for the runtime, and
/// what CellGov did with the call.
///
/// The outcome reaches the log only. No guest state depends on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lv2Answer {
    /// The packet.
    pub dispatch: Lv2Dispatch,
    /// Whether CellGov models the call.
    pub outcome: Outcome,
}

impl Lv2Answer {
    /// The answer of a call that CellGov models.
    pub(crate) fn handled(dispatch: Lv2Dispatch) -> Self {
        let outcome = Outcome::Handled;
        Self { dispatch, outcome }
    }

    /// The answer of a call whose result is assumed, because CellGov lacks
    /// the part `gap`.
    pub(crate) fn stubbed(gap: Gap, dispatch: Lv2Dispatch) -> Self {
        let outcome = Outcome::Stubbed(gap);
        Self { dispatch, outcome }
    }

    /// The answer of a call whose checks CellGov models, and whose `CELL_OK`
    /// is a stub for the part `gap`. An error is a stub only if the call also
    /// writes memory.
    pub(crate) fn stubbed_ok(gap: Gap, dispatch: Lv2Dispatch) -> Self {
        let refused = matches!(
            &dispatch,
            Lv2Dispatch::Immediate { code, effects } if *code != 0 && effects.is_empty()
        );
        if refused {
            Self::handled(dispatch)
        } else {
            Self::stubbed(gap, dispatch)
        }
    }

    /// The answer of a call that CellGov does not know, because it lacks the
    /// part `gap`. `dispatch` lets the run go on.
    pub(crate) fn missing(gap: Gap, dispatch: Lv2Dispatch) -> Self {
        let outcome = Outcome::Missing(gap);
        Self { dispatch, outcome }
    }
}

/// The GPR image of a received event: `source` in r4, then `data1`,
/// `data2`, `data3` in r5..=r7.
///
/// `sys_event_queue_receive` writes no `sys_event_t`. The user-mode
/// wrapper copies r4..=r7 into that struct in field order after the
/// `sc` returns.
pub fn event_registers(payload: &crate::sync_primitives::EventPayload) -> Vec<(u8, u64)> {
    vec![
        (4, payload.source),
        (5, payload.data1),
        (6, payload.data2),
        (7, payload.data3),
    ]
}

/// PPC64-ABI seed values for a new child PPU thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpuThreadInitState {
    /// First OPD word -- NIP for the child.
    pub entry_code: u64,
    /// Second OPD word -- r2 (TOC) for the child.
    pub entry_toc: u64,
    /// r3.
    pub arg: u64,
    /// Values for r4 through r10.
    /// `sys_ppu_thread_create` leaves them zero. A callback worker copies them from the parent.
    pub extra_args: [u64; 7],
    /// r1: 16-byte back-chain area at the top of the stack.
    pub stack_top: u64,
    /// Set r13 to the guest's `ppu_thread_param_t.tls` value.
    /// The creating thread's wrapper provides the TLS block.
    /// Guest exit code uses r13 to find its thread records.
    pub tls_base: u64,
    /// Loaded into LR; entered if the child returns from entry.
    pub lr_sentinel: u64,
}

/// What fills an SPU's local store at group start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SpuLoadImage {
    /// A kernel-held image: the ELF the loader parses into local store.
    Elf(Vec<u8>),
    /// A user-type image: segments already resolved to local-store
    /// placements, in table order.
    Segments(Vec<crate::image::LsSegment>),
}

/// SPU initial state keyed by slot index in [`Lv2Dispatch::RegisterSpu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpuInitState {
    /// What to place in the SPU's local store.
    pub image: SpuLoadImage,
    /// Entry PC within the local store.
    pub entry_pc: u32,
    /// r1.
    pub stack_ptr: u32,
    /// r3..=r6.
    pub args: [u64; 4],
    /// Owning thread group, used for join tracking.
    pub group_id: u32,
}

/// Why the LV2 host is blocking the caller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lv2BlockReason {
    /// `sys_spu_thread_group_join`.
    ThreadGroupJoin {
        /// Target thread group id.
        group_id: u32,
    },
    /// `sys_ppu_thread_join`.
    PpuThreadJoin {
        /// Target PPU thread id.
        target: u64,
    },
    /// `sys_lwmutex_lock` on a contended lwmutex.
    LwMutex {
        /// Target lwmutex id.
        id: u32,
    },
    /// `sys_mutex_lock` on a contended heavy mutex.
    Mutex {
        /// Target mutex id.
        id: u32,
    },
    /// `sys_semaphore_wait` on an empty semaphore.
    Semaphore {
        /// Target semaphore id.
        id: u32,
    },
    /// `sys_event_queue_receive` on an empty queue.
    EventQueue {
        /// Target event queue id.
        id: u32,
    },
    /// `sys_event_flag_wait` on an unsatisfied mask.
    EventFlag {
        /// Target event flag id.
        id: u32,
    },
    /// Blocking `sys_uart_receive` on an empty reply stream; the next
    /// `sys_uart_send` that stages bytes wakes it. Untimed.
    Uart,
    /// `sys_usbd_receive_event` with no event queued; only
    /// `sys_usbd_finalize` wakes it, with the terminate triple.
    /// Untimed.
    UsbdEvent {
        /// Driver handle the wait was issued on.
        handle: u32,
    },
    /// In `sys_cond_wait`, the caller releases `mutex_id` before it parks.
    /// See [`PendingResponse::CondWakeReacquire`] for the reacquisition contract.
    Cond {
        /// Target cond variable id.
        id: u32,
        /// Companion mutex released at park, re-acquired at wake.
        mutex_id: u32,
        /// Which mutex table `mutex_id` names (distinct id spaces).
        mutex_kind: CondMutexKind,
    },
    /// In `_sys_lwcond_queue_wait`, the caller releases `lwmutex_id` before it parks.
    ///
    /// A signal does one of these:
    ///
    /// - It moves the caller onto that lwmutex's sleep queue.
    /// - It wakes the caller.
    LwCond {
        /// Target lwcond id.
        id: u32,
        /// The lwmutex released at park.
        lwmutex_id: u32,
    },
}

/// Wake operations from a timed wait expiry, with the wake fields of [`Lv2Dispatch::WakeAndReturn`].
///
/// An empty outcome reports a host invariant break and leaves the unit parked.
/// If an update has no matching wake, the unit stays parked without a deadline.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExpiredWait {
    /// Units whose pending responses resolve now.
    pub woken_unit_ids: Vec<UnitId>,
    /// Per-waiter overrides applied to the pending response table.
    pub response_updates: Vec<(UnitId, PendingResponse)>,
    /// Effects committed alongside the expiry.
    pub effects: Vec<Effect>,
}

/// The runtime stores the completion for each parked PPU under its `UnitId`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingResponse {
    /// On wake, set r3 = `code`. No out-pointer writes.
    ReturnCode {
        /// Return code written to r3 on wake.
        code: u64,
    },
    /// On wake, set r3 = `code` and write `cause` / `status` to the
    /// guest out-pointers.
    ThreadGroupJoin {
        /// Used for wake matching.
        group_id: u32,
        /// Return code written to r3 on wake.
        code: u64,
        /// Guest out-pointer receiving `cause` (u32 BE).
        cause_ptr: u32,
        /// Guest out-pointer receiving `status` (u32 BE).
        status_ptr: u32,
        /// The group's cause when the joiner parks; the wake writes the
        /// cause the group finishes with.
        cause: u32,
        /// The group's status when the joiner parks; the wake writes
        /// the status the group finishes with.
        status: u32,
    },
    /// On wake, write the exit value (u64 BE) to `status_out_ptr`
    /// and set r3 = 0.
    PpuThreadJoin {
        /// Trace/diagnostic only; wake matching uses the pending
        /// table entry, not this field.
        target: u64,
        /// Guest out-pointer receiving the exit value (u64 BE).
        status_out_ptr: u32,
    },
    /// Return the event with [`event_registers`] and set r3 to zero at wake.
    /// The user-mode wrapper writes the event at `out_ptr`.
    ///
    /// # Panics
    ///
    /// The runtime panics if `payload` is `None` at wake.
    EventQueueReceive {
        /// The caller's `sys_event_t *` argument, kept for the
        /// response hash and diagnostics; never written.
        out_ptr: u32,
        /// Payload that the send-side response update supplies.
        payload: Option<EventPayload>,
    },
    /// At wake, write `observed` as a big-endian `u64` to `result_ptr`. Set r3 to zero.
    /// `sys_event_flag_set` supplies `observed` through a response update.
    EventFlagWake {
        /// Guest out-pointer receiving `observed` (u64 BE).
        result_ptr: u32,
        /// Flag pattern that `sys_event_flag_set` supplies.
        observed: u64,
    },
    /// Return `CELL_ECANCELED` to a waiter that `sys_event_flag_cancel` wakes.
    ///
    /// If `result_ptr` is nonzero, write the big-endian `u64` pattern in each waiter's address space.
    /// The host captures that pattern once at cancellation.
    EventFlagCancelWake {
        /// Guest out-pointer receiving `observed` (u64 BE).
        result_ptr: u32,
        /// Flag pattern captured once at cancel time.
        observed: u64,
    },
    /// Tracks the mutex that the waiter must reacquire before it returns from `sys_cond_wait`.
    /// The host handles reacquisition on signal or timeout and stages a `ReturnCode`.
    /// If another thread holds the mutex, the waiter moves to its queue with that response pending.
    ///
    /// # Invariant
    ///
    /// The target mutex stays live while a cond waiter holds a reference.
    /// `sys_mutex_destroy` and `sys_lwmutex_destroy` return `CELL_EBUSY` during that interval.
    CondWakeReacquire {
        /// Mutex re-acquired before returning r3 = 0.
        mutex_id: u32,
        /// Which mutex table `mutex_id` names (distinct id spaces).
        mutex_kind: CondMutexKind,
    },
    /// Complete an lwmutex grant at wake and return zero in r3.
    ///
    /// If `mutex_ptr` is zero, the runtime writes only r3.
    /// Otherwise, the runtime updates the user-space mutex:
    ///
    /// - Set `owner` to `caller`.
    /// - Set `recursive_count` to one.
    /// - Decrement `waiter`.
    LwMutexWake {
        /// User-space `sys_lwmutex_t` address (offset 0 = owner,
        /// offset 4 = waiter, offset 12 = recursive_count).
        mutex_ptr: u32,
        /// Caller's PPU thread id (low 32 bits of `PpuThreadId`),
        /// written into the user-space owner slot.
        caller: u32,
    },
}

macro_rules! pending_response_variant_tags {
    ($($variant:pat => $tag:expr),+ $(,)?) => {
        /// Number of response variants with stable tags.
        pub const VARIANT_COUNT: usize = [$(stringify!($variant)),+].len();

        /// Stable variant discriminant for `response_updates` variant-tag
        /// checks in [`Lv2Dispatch::WakeAndReturn`] and
        /// [`Lv2Dispatch::BlockAndWake`].
        pub fn variant_tag(&self) -> u8 {
            match self {
                $($variant => $tag),+
            }
        }
    };
}

impl PendingResponse {
    pending_response_variant_tags! {
        PendingResponse::ReturnCode { .. } => 0,
        PendingResponse::ThreadGroupJoin { .. } => 1,
        PendingResponse::PpuThreadJoin { .. } => 2,
        PendingResponse::EventQueueReceive { .. } => 3,
        PendingResponse::EventFlagWake { .. } => 4,
        PendingResponse::CondWakeReacquire { .. } => 5,
        PendingResponse::LwMutexWake { .. } => 6,
        PendingResponse::EventFlagCancelWake { .. } => 7,
    }
}

/// Which mutex table [`PendingResponse::CondWakeReacquire`] targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CondMutexKind {
    /// `mutex_id` names a `sys_lwmutex_t`.
    LwMutex,
    /// `mutex_id` names a heavy `sys_mutex_t`.
    Mutex,
}

#[cfg(test)]
#[path = "tests/dispatch_tests.rs"]
mod tests;
