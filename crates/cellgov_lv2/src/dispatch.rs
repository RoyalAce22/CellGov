//! [`Lv2Dispatch`] packets: pure-data replies from `Lv2Host::dispatch`
//! telling the runtime how to complete a syscall.
//!
//! # Source-unit invariant
//! The *source* is the caller's `UnitId`. Variants that block or mutate
//! the caller ([`Lv2Dispatch::Block`], [`Lv2Dispatch::BlockAndWake`],
//! [`Lv2Dispatch::PpuThreadCreate`], [`Lv2Dispatch::PpuThreadExit`])
//! do so implicitly. The runtime touches another unit only through one
//! of these:
//!
//! - an explicit `woken_unit_ids` entry
//! - an explicit `finished_units` entry
//! - an explicit `units` entry of [`Lv2Dispatch::SpuGroupSuspension`]
//! - the `unit` of [`Lv2Dispatch::RawSpuDestroy`],
//!   [`Lv2Dispatch::RawSpuReadPuintMb`] or [`Lv2Dispatch::PpuThreadStart`]
//! - for [`Lv2Dispatch::SpuGroupTerminate`], a joiner parked on the
//!   named group

use std::collections::BTreeMap;

use cellgov_effects::Effect;
use cellgov_event::UnitId;

use crate::sync_primitives::EventPayload;

/// How the runtime should complete a dispatched syscall.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lv2Dispatch {
    /// Commit `effects`, then write `code` (0 = `CELL_OK`) to r3.
    ///
    /// Effects commit regardless of `code`, so error paths must emit
    /// `effects = vec![]` -- otherwise a `SharedWriteIntent` paired
    /// with an error return still commits the write.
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
    /// Park the caller; `pending` is applied at wake time.
    ///
    /// A sync-primitive wait handler returns it when its predicate
    /// fails, after it enqueues the caller on the primitive's waiter
    /// list. The predicate fails in these cases:
    ///
    /// - the mutex or lwmutex is owned;
    /// - the semaphore count is zero or negative;
    /// - the event queue is empty;
    /// - the event flag mask is not satisfied;
    /// - the call is a cond or lwcond wait whose mutex release wakes no
    ///   waiter. A release that gives the mutex to a waiter returns
    ///   [`Self::BlockAndWake`].
    ///
    /// A PPU thread join, an SPU thread group join, a blocking UART
    /// receive and a USB driver event receive also return it;
    /// [`Lv2BlockReason`] names each producer.
    ///
    /// The runtime applies `effects`, records `pending` in its syscall
    /// response table, and moves the caller from `Runnable` to
    /// `Blocked`.
    Block {
        /// Why the caller is being parked.
        reason: Lv2BlockReason,
        /// Wake-time response applied when the caller resumes.
        pending: PendingResponse,
        /// Effects committed at park time.
        effects: Vec<Effect>,
    },
    /// `sys_ppu_thread_exit`: source becomes Finished, joiners wake.
    ///
    /// Joiners hold a [`PendingResponse::PpuThreadJoin`]; the wake
    /// writes `exit_value` (u64 BE) to the joiner's `status_out_ptr`
    /// and sets r3 = 0. The source's r3 is not written.
    ///
    /// `lwmutex_inheritors` carries peers parked on kernel-side lwmutex
    /// sleep queues whose held lwmutexes were transferred by the exit
    /// (one transfer per lwmutex with a non-empty waiter list, in id
    /// order). Each entry's pending [`PendingResponse::LwMutexWake`]
    /// resolves via the usual sync-wake path. Real PS3 strands these
    /// waiters; the transfer is a deterministic-oracle simplification
    /// so a guest printf returning to `sys_ppu_thread_exit` without
    /// flushing its stdio lock still allows progress.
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
    /// Release-side completion: source returns `code`, each unit in
    /// `woken_unit_ids` resolves its pending response.
    ///
    /// Emitted by lwmutex/mutex unlock, semaphore post, event-queue
    /// send, event-flag set, and cond signal. `response_updates`
    /// carries per-waiter overrides for primitives whose wake payload
    /// is known only at release time.
    ///
    /// The runtime applies the parts in this order:
    ///
    /// 1. It applies `effects`.
    /// 2. It writes `code` to the source's r3.
    /// 3. It applies each `response_updates` entry.
    /// 4. For each unit in `woken_unit_ids`, it takes the pending
    ///    response, writes r3 and the out-pointer effects, and moves the
    ///    unit from `Blocked` to `Runnable`.
    ///
    /// # Invariants
    /// - Every `response_updates` key is in `woken_unit_ids` or still
    ///   parked with a staged response (cond signal restages a
    ///   contended waiter's response as the mutex-grant response
    ///   without waking it).
    /// - A non-[`PendingResponse::ReturnCode`] update's
    ///   [`PendingResponse::variant_tag`] matches the existing entry's
    ///   tag; `ReturnCode` may replace any variant as the
    ///   cancel/timeout override. The one payload-carrying exception
    ///   is [`PendingResponse::EventFlagWake`] refined to
    ///   [`PendingResponse::EventFlagCancelWake`] by
    ///   `sys_event_flag_cancel`.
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
    /// Source blocks and other units wake in the same dispatch.
    ///
    /// Emitted by `sys_cond_wait`: releasing the associated mutex can
    /// transfer ownership to a parked mutex waiter, which wakes in the
    /// same step the cond caller blocks. The source's r3 resolves at
    /// wake time via `pending`.
    ///
    /// Same `woken_unit_ids` / `response_updates` invariants as
    /// [`Self::WakeAndReturn`].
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
    /// `_sys_process_spawn` / `sys_process_spawns_a_self2` with the
    /// marshalled block already parsed and the image bytes resolved.
    ///
    /// The host has minted `pid` and inserted the child's process
    /// entry; the runtime creates the child's address space, loads
    /// `elf_bytes` through the installed spawn loader, registers the
    /// primary-thread unit, and writes `pid` (u32 BE) to
    /// `pid_out_ptr` in the caller's space. A load failure removes
    /// the process entry via `Lv2Host::unbind_spawned_process`.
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
    /// `sys_ppu_thread_create` with the OPD already resolved.
    ///
    /// The host reads the 16 BE OPD bytes via
    /// `Lv2Runtime::read_committed` before emitting this variant; a
    /// bad descriptor address surfaces as
    /// `Immediate { code: CELL_EFAULT }` and no child is registered.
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
    /// `sys_spu_thread_group_suspend` or `sys_spu_thread_group_resume`:
    /// the host already marked the group. The runtime holds each of
    /// `units` out of the runnable set (`suspended`) or releases them,
    /// then writes 0 to the source's r3.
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
    /// [`Self::Immediate`] whose result also lands in GPRs beyond
    /// r3: `registers` are `(gpr, value)` pairs the caller sees
    /// alongside `code`. `sys_event_queue_receive` returns the event
    /// in r4..=r7 this way; its pointer argument is never written.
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
///
/// `entry_code` / `entry_toc` are the resolved OPD words, not the OPD
/// descriptor address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PpuThreadInitState {
    /// First OPD word -- NIP for the child.
    pub entry_code: u64,
    /// Second OPD word -- r2 (TOC) for the child.
    pub entry_toc: u64,
    /// r3.
    pub arg: u64,
    /// r4..=r10. All zero on the `sys_ppu_thread_create` path (which
    /// only carries one argument). Populated for the callback-dispatch
    /// worker path so a title-supplied callback receives the full
    /// 8-register argument set captured at the parent's call site.
    pub extra_args: [u64; 7],
    /// r1: 16-byte back-chain area at the top of the stack.
    pub stack_top: u64,
    /// r13: the guest `ppu_thread_param_t.tls` field, verbatim. The
    /// kernel does no child TLS allocation or validation; the
    /// creating thread's wrapper prepared the block, and guest exit
    /// protocols recover per-thread records from this value.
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

/// Per-slot SPU init state; the slot index is the
/// [`Lv2Dispatch::RegisterSpu`]`::inits` key.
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
    /// `sys_cond_wait`. Caller released `mutex_id` on entry and
    /// re-acquires on wake via [`PendingResponse::CondWakeReacquire`].
    Cond {
        /// Target cond variable id.
        id: u32,
        /// Companion mutex released at park, re-acquired at wake.
        mutex_id: u32,
        /// Which mutex table `mutex_id` names (distinct id spaces).
        mutex_kind: CondMutexKind,
    },
    /// `_sys_lwcond_queue_wait`. The caller released `lwmutex_id` on
    /// entry.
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

/// Outcome of a timed wait expiring, shaped like the wake half of
/// [`Lv2Dispatch::WakeAndReturn`] (there is no releasing source, so no
/// source return code).
///
/// An empty outcome means the expiry was refused as a host invariant
/// break; the unit stays parked. A `response_updates` entry without a
/// matching `woken_unit_ids` entry re-parks the unit untimed (the
/// cond-timeout path contending on its mutex).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ExpiredWait {
    /// Units whose pending responses resolve now.
    pub woken_unit_ids: Vec<UnitId>,
    /// Per-waiter overrides applied to the pending response table.
    pub response_updates: Vec<(UnitId, PendingResponse)>,
    /// Effects committed alongside the expiry.
    pub effects: Vec<Effect>,
}

/// What the runtime should do when a blocked PPU is woken.
///
/// Stored in the runtime's `SyscallResponseTable`, keyed by the
/// blocked unit's `UnitId`.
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
    /// On wake, stage the event as the [`event_registers`] image
    /// (r4..=r7 = source / data1 / data2 / data3) and set r3 = 0. The
    /// kernel never writes `out_ptr`; the guest's stub stores the
    /// registers there itself.
    ///
    /// # Panics
    /// `payload = None` at wake time: the send-side dispatch forgot a
    /// `response_updates` entry. The runtime panics rather than
    /// deliver zero u64s the guest cannot distinguish from a real
    /// event.
    EventQueueReceive {
        /// The caller's `sys_event_t *` argument, kept for the
        /// response hash and diagnostics; never written.
        out_ptr: u32,
        /// Filled in at wake time by the send side.
        payload: Option<EventPayload>,
    },
    /// On wake, write `observed` (u64 BE) to `result_ptr` and set
    /// r3 = 0. `observed` is filled by the matching
    /// `sys_event_flag_set` via `response_updates`.
    EventFlagWake {
        /// Guest out-pointer receiving `observed` (u64 BE).
        result_ptr: u32,
        /// Filled in at wake time by the set side.
        observed: u64,
    },
    /// On wake, write `observed` (u64 BE) to a non-null `result_ptr`
    /// and set r3 = `CELL_ECANCELED`. Staged by
    /// `sys_event_flag_cancel` for each drained waiter, so the store
    /// resolves in the waiter's space, not the canceller's. Every
    /// drained waiter reports the same pattern, captured once at
    /// cancel time.
    EventFlagCancelWake {
        /// Guest out-pointer receiving `observed` (u64 BE).
        result_ptr: u32,
        /// Flag pattern captured once at cancel time.
        observed: u64,
    },
    /// On wake, re-acquire `mutex_id` before returning r3 = 0. A held
    /// mutex re-parks the caller on its waiter list; the pending
    /// entry is replaced by `ReturnCode { code: 0 }`.
    ///
    /// # Invariant
    /// The target mutex is alive -- `sys_mutex_destroy` /
    /// `sys_lwmutex_destroy` reject with `CELL_EBUSY` while any
    /// cond waiter references it. An empty table entry at wake time
    /// is a host-level invariant break.
    CondWakeReacquire {
        /// Mutex re-acquired before returning r3 = 0.
        mutex_id: u32,
        /// Which mutex table `mutex_id` names (distinct id spaces).
        mutex_kind: CondMutexKind,
    },
    /// On wake, claim ownership of the user-space `sys_lwmutex_t`:
    /// write `owner = caller`, `recursive_count = 1`, decrement the
    /// `waiter` field, and set r3 = 0.
    ///
    /// `mutex_ptr == 0` means the raw LV2 syscall path was used (no
    /// user-space struct), and the wake just sets r3 = 0.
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
