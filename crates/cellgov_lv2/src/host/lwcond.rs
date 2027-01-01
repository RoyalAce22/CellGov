//! LV2 dispatch for lightweight condition variables.
//! The kernel controls the wait queues. The `liblv2.prx` wrappers update the owner and waiter count in user space.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::process::SYS_LWCOND_OBJECT;
use cellgov_ps3_abi::lv2::sync::{lwcond_signal_mode, LWCOND_SIGNAL_ANY_THREAD};
use cellgov_time::GuestTicks;

use crate::dispatch::{Lv2BlockReason, Lv2Dispatch, PendingResponse};
use crate::host::Lv2Host;
use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::LwMutexRelease;

/// The part that the refusal of a signal mode lacks. CellGov chose the code.
const UNKNOWN_MODE: Gap = Gap::not_modelled(
    System::Lv2,
    "the refusal of a lightweight condition signal mode",
);

impl Lv2Host {
    /// Creates a lightweight condition variable bound to `lwmutex_id`.
    ///
    /// # Errors
    ///
    /// The handler checks these conditions in order.
    ///
    /// - `CELL_ESRCH` when no lightweight mutex has the ID.
    /// - `CELL_EFAULT` when `id_ptr` is null. CellGov adds this check.
    /// - `CELL_EAGAIN` when the process reaches its kernel ID limit.
    pub(super) fn dispatch_lwcond_create(
        &mut self,
        id_ptr: u32,
        lwmutex_id: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if self.state.lwmutexes.lookup(lwmutex_id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if let Some(d) = self.efault_if_null(&[id_ptr]) {
            return d;
        }
        let Some(id) = self.alloc_id(requester, SYS_LWCOND_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        self.state.lwconds.create_with_id(id, lwmutex_id);
        self.state.process_counts.lwcond_inc();
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    /// `_sys_lwcond_destroy` (112).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` when no lwcond has the id.
    /// - `CELL_EBUSY` while a thread waits on the lwcond.
    pub(super) fn dispatch_lwcond_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.lwconds.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        self.state.lwconds.destroy(id);
        self.release_id(id);
        self.state.process_counts.lwcond_dec();
        Lv2Dispatch::immediate(0)
    }

    /// Parks the caller on the lightweight condition variable, then releases its lightweight mutex.
    ///
    /// The caller resumes with one of these results.
    ///
    /// - 0 when a signal gives the caller the lightweight mutex.
    /// - `CELL_EBUSY` when the signaling thread could not take the lightweight mutex.
    /// - `CELL_ETIMEDOUT` when the deadline expires.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` if the requester is not a PPU thread or either object ID is unknown.
    /// - `CELL_EDEADLK` if the caller already waits on the condition variable. This indicates an invariant break.
    pub(super) fn dispatch_lwcond_queue_wait(
        &mut self,
        id: u32,
        lwmutex_id: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if self.state.lwconds.lookup(id).is_none()
            || self.state.lwmutexes.lookup(lwmutex_id).is_none()
        {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if !self.state.lwconds.enqueue_waiter(id, caller) {
            self.record_invariant_break(
                "lwcond_queue_wait.duplicate_waiter",
                format_args!("lwcond {id}: caller {caller:?} already on its queue"),
            );
            return Lv2Dispatch::immediate(errno::CELL_EDEADLK.into());
        }
        let reason = Lv2BlockReason::LwCond { id, lwmutex_id };
        // Stage success for the wake that gives the caller the lightweight mutex.
        // A refusal or timeout replaces this response.
        let pending = PendingResponse::LwMutexWake {
            mutex_ptr: 0,
            caller: caller.raw() as u32,
        };
        match self
            .state
            .lwmutexes
            .release_and_wake_next(lwmutex_id, caller)
        {
            LwMutexRelease::Transferred { new_owner } => {
                let woken_unit_ids = self
                    .resolve_wake_thread(new_owner, "lwcond_queue_wait.Transferred")
                    .into_iter()
                    .collect();
                Lv2Dispatch::BlockAndWake {
                    reason,
                    pending,
                    woken_unit_ids,
                    response_updates: vec![],
                    effects: vec![],
                }
            }
            LwMutexRelease::Signaled | LwMutexRelease::Unknown => Lv2Dispatch::Block {
                reason,
                pending,
                effects: vec![],
            },
        }
    }

    /// Signals the named waiter or the first waiter if `ppu_thread_id` is [`LWCOND_SIGNAL_ANY_THREAD`].
    ///
    /// For [`LWCOND_SIGNAL_ANY_THREAD`] on an empty queue, the result depends on [`lwcond_signal_mode`].
    ///
    /// - 0 for [`lwcond_signal_mode::NOT_OWNED`].
    /// - `CELL_ENOENT` for [`lwcond_signal_mode::FORCED`].
    /// - `CELL_EPERM` for [`lwcond_signal_mode::OWNED`].
    ///
    /// The `liblv2.prx` wrapper treats each result as a signal that wakes no waiter.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for an invalid mode. CellGov supplies this return code.
    /// - `CELL_ESRCH` if any of these checks fail, in this order:
    ///   - The condition variable ID names a known condition variable.
    ///   - `ppu_thread_id` names a thread.
    ///   - If the mode requires a lightweight mutex, `lwmutex_id` names a known lightweight mutex.
    /// - `CELL_EPERM` if the named thread does not wait on the condition variable.
    pub(super) fn dispatch_lwcond_signal(
        &mut self,
        id: u32,
        lwmutex_id: u32,
        ppu_thread_id: u32,
        mode: u32,
    ) -> Lv2Dispatch {
        if !(lwcond_signal_mode::OWNED..=lwcond_signal_mode::FORCED).contains(&mode) {
            self.assume(UNKNOWN_MODE);
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if self.state.lwconds.lookup(id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        let target = (ppu_thread_id != LWCOND_SIGNAL_ANY_THREAD)
            .then(|| PpuThreadId::new(u64::from(ppu_thread_id)));
        if target.is_some_and(|t| self.state.ppu_threads.get(t).is_none()) {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        if mode != lwcond_signal_mode::NOT_OWNED
            && self.state.lwmutexes.lookup(lwmutex_id).is_none()
        {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        let woken = match target {
            Some(t) => self.state.lwconds.remove_waiter(id, t).then_some(t),
            None => self.state.lwconds.dequeue_one(id),
        };
        let Some(waiter) = woken else {
            let code = match (target, mode) {
                (None, lwcond_signal_mode::NOT_OWNED) => 0,
                (None, lwcond_signal_mode::FORCED) => errno::CELL_ENOENT.into(),
                _ => errno::CELL_EPERM.into(),
            };
            return Lv2Dispatch::immediate(code);
        };
        let Some(unit) = self.resolve_wake_thread(waiter, "lwcond_signal.waiter") else {
            return Lv2Dispatch::immediate(0);
        };
        match mode {
            lwcond_signal_mode::NOT_OWNED => coded_wake(vec![unit], errno::CELL_EBUSY.into(), 0),
            lwcond_signal_mode::OWNED => {
                if self.lwcond_move_to_lwmutex(waiter, lwmutex_id) {
                    Lv2Dispatch::immediate(0)
                } else {
                    coded_wake(vec![unit], errno::CELL_ESRCH.into(), 0)
                }
            }
            _ => self.lwcond_forced_hand_off(waiter, unit, lwmutex_id),
        }
    }

    /// Signals all waiters.
    /// In [`lwcond_signal_mode::OWNED`] mode, the result counts waiters for which the handler resolves a unit.
    ///
    /// # Errors
    ///
    /// - `CELL_EINVAL` for a mode other than `OWNED` or `NOT_OWNED`. CellGov supplies this return code.
    /// - `CELL_ESRCH` if any of these checks fail, in this order:
    ///   - The condition variable ID names a known condition variable.
    ///   - If the mode is `OWNED`, `lwmutex_id` names a known lightweight mutex.
    pub(super) fn dispatch_lwcond_signal_all(
        &mut self,
        id: u32,
        lwmutex_id: u32,
        mode: u32,
    ) -> Lv2Dispatch {
        if mode != lwcond_signal_mode::OWNED && mode != lwcond_signal_mode::NOT_OWNED {
            self.assume(UNKNOWN_MODE);
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if self.state.lwconds.lookup(id).is_none()
            || (mode == lwcond_signal_mode::OWNED
                && self.state.lwmutexes.lookup(lwmutex_id).is_none())
        {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        let waiters = self.state.lwconds.drain_all(id).unwrap_or_default();
        let waiters = waiters.into_iter().map(|waiter| (waiter, waiter));
        let units = self.collect_wakes("lwcond_signal_all.waiter", waiters);
        if mode == lwcond_signal_mode::NOT_OWNED {
            let units = units.into_iter().map(|(unit, _)| unit).collect();
            return coded_wake(units, errno::CELL_EBUSY.into(), 0);
        }
        let moved = units.len() as u64;
        let stranded: Vec<UnitId> = units
            .into_iter()
            .filter(|&(_, waiter)| !self.lwcond_move_to_lwmutex(waiter, lwmutex_id))
            .map(|(unit, _)| unit)
            .collect();
        if stranded.is_empty() {
            return Lv2Dispatch::immediate(moved);
        }
        coded_wake(stranded, errno::CELL_ESRCH.into(), moved)
    }

    /// Queues `waiter` on the lightweight mutex that the signaling thread owns.
    ///
    /// If the queue refuses the waiter, this method records an invariant break and returns `false`.
    fn lwcond_move_to_lwmutex(&mut self, waiter: PpuThreadId, lwmutex_id: u32) -> bool {
        let Err(err) = self.state.lwmutexes.enqueue_waiter(lwmutex_id, waiter) else {
            return true;
        };
        self.record_invariant_break(
            "lwcond_signal.lwmutex_enqueue",
            format_args!(
                "enqueue on lwmutex {lwmutex_id} failed for {waiter:?}: {err:?}; \
                 waking with ESRCH to avoid stranding"
            ),
        );
        false
    }

    /// Transfers the lightweight mutex after a forced signal.
    ///
    /// - If the sleep queue has a sleeper, its first sleeper acquires the mutex and `waiter` joins the queue.
    /// - If the mutex queue is empty, `waiter` acquires the mutex.
    fn lwcond_forced_hand_off(
        &mut self,
        waiter: PpuThreadId,
        unit: UnitId,
        lwmutex_id: u32,
    ) -> Lv2Dispatch {
        let has_sleepers = self
            .state
            .lwmutexes
            .lookup(lwmutex_id)
            .is_some_and(|m| !m.waiters().is_empty());
        if !has_sleepers {
            return Lv2Dispatch::WakeAndReturn {
                code: 0,
                woken_unit_ids: vec![unit],
                response_updates: vec![],
                effects: vec![],
            };
        }
        if !self.lwcond_move_to_lwmutex(waiter, lwmutex_id) {
            return coded_wake(vec![unit], errno::CELL_ESRCH.into(), 0);
        }
        let woken_unit_ids = match self
            .state
            .lwmutexes
            .release_and_wake_next(lwmutex_id, waiter)
        {
            LwMutexRelease::Transferred { new_owner } => self
                .resolve_wake_thread(new_owner, "lwcond_signal.forced_hand_off")
                .into_iter()
                .collect(),
            LwMutexRelease::Signaled | LwMutexRelease::Unknown => vec![],
        };
        Lv2Dispatch::WakeAndReturn {
            code: 0,
            woken_unit_ids,
            response_updates: vec![],
            effects: vec![],
        }
    }
}

/// Stages separate return codes for the signaling thread and the waiters.
///
/// `CELL_EBUSY` tells a waiter to acquire the lightweight mutex itself.
fn coded_wake(units: Vec<UnitId>, waiter_code: u64, code: u64) -> Lv2Dispatch {
    let response_updates = units
        .iter()
        .map(|&unit| (unit, PendingResponse::ReturnCode { code: waiter_code }))
        .collect();
    Lv2Dispatch::WakeAndReturn {
        code,
        woken_unit_ids: units,
        response_updates,
        effects: vec![],
    }
}

#[cfg(test)]
#[path = "tests/lwcond_tests.rs"]
mod tests;
