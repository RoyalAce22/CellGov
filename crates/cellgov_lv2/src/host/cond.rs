//! LV2 dispatch for condition variables. A signal applies only to current waiters.
//! After a signal, a waiter must reacquire the mutex to resume successfully.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::ipc::{
    CELLSYSUTIL_COND0_IPC_KEY_BASE, CELLSYSUTIL_COND1_IPC_KEY_BASE, CELLSYSUTIL_SHM_IPC_KEY,
    CELLSYSUTIL_SLOT_COUNT, CELLSYSUTIL_SLOT_CURSOR_OFFSET, CELLSYSUTIL_SLOT_LIMIT_OFFSET,
    CELLSYSUTIL_SLOT_STRIDE,
};
use cellgov_ps3_abi::lv2::process::SYS_COND_OBJECT;
use cellgov_ps3_abi::lv2::sync::SYS_SYNC_PROCESS_SHARED;

use crate::dispatch::{CondMutexKind, Lv2Dispatch, PendingResponse};
use crate::host::guest_struct::{read_be_u32, read_be_u64};
use crate::host::{Lv2Host, Lv2Runtime};
use crate::ppu_thread::PpuThreadId;
use cellgov_time::GuestTicks;

impl Lv2Host {
    pub(super) fn dispatch_cond_create(
        &mut self,
        id_ptr: u32,
        mutex_id: u32,
        attr_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // Read the entire attribute block before the mutex lookup.
        // The null id pointer check follows the mutex lookup in CellGov.
        // No capture orders the null id pointer check against a stale mutex.
        // Facts: `lv2.cond.create_attribute_order`, `lv2.cond.create_null_output`.
        use cellgov_ps3_abi::lv2::sync::cond_attribute as attr_layout;
        let attr = match attr_ptr {
            0 => None,
            _ => crate::host::guest_struct::GuestStruct::read(
                rt,
                u64::from(attr_ptr),
                attr_layout::SIZE as usize,
            ),
        };
        let Some(attr) = attr else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        // Facts: `lv2.cond.create_pshared_values`, `lv2.cond.create_shared_key`, `lv2.cond.create_shared_flags`, `lv2.cond.create_shared_mutex`.
        // No capture orders the key and flag checks against a stale mutex.
        let pshared = attr.u32_at(attr_layout::PSHARED_OFFSET);
        if pshared != SYS_SYNC_PROCESS_SHARED
            && pshared != cellgov_ps3_abi::lv2::sync::SYS_SYNC_NOT_PROCESS_SHARED
        {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let shared = pshared == SYS_SYNC_PROCESS_SHARED;
        if shared {
            let ipc_key = attr.u64_at(attr_layout::IPC_KEY_OFFSET);
            let flags = attr.u32_at(attr_layout::FLAGS_OFFSET);
            if ipc_key == 0 || !(1..=3).contains(&flags) {
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        }
        let Some(mutex) = self.state.mutexes.lookup(mutex_id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if shared && !mutex.attrs().process_shared {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if id_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(id) = self.alloc_id(requester, SYS_COND_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        if self
            .state
            .conds
            .create_with_id(id, mutex_id, CondMutexKind::Mutex)
            .is_err()
        {
            self.release_id(id);
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        let bound = self.state.mutexes.bind_cond(mutex_id, shared);
        debug_assert!(bound, "mutex 0x{mutex_id:08x} vanished after its lookup");
        if shared {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a condition variable that processes share",
            ));
        }
        if let Some(ipc_key) = cond_attr_ipc_key(attr_ptr, rt) {
            if ipc_key != 0 {
                self.derived.cond_ipc_keys.insert(id, ipc_key);
                if super::is_system_ipc_key(ipc_key) {
                    self.obs.system_ipc_witness.cond_creates += 1;
                    self.obs.system_ipc_witness.note_key(ipc_key);
                }
            }
        }
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    pub(super) fn dispatch_cond_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.conds.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        if entry.mutex_kind() == CondMutexKind::Mutex {
            let mutex_id = entry.mutex_id();
            if !self.state.mutexes.unbind_cond(mutex_id) {
                self.log_invariant_break(
                    "dispatch.cond_destroy_unbound_mutex",
                    format_args!("cond 0x{id:08x}: mutex 0x{mutex_id:08x} holds no live cond"),
                );
            }
        }
        self.state.conds.destroy(id);
        self.release_id(id);
        self.derived.cond_ipc_keys.remove(&id);
        Lv2Dispatch::immediate(0)
    }

    /// Checks whether the seeded cellSysutil ring can satisfy a mid-record refill wait immediately.
    fn cond_ring_wake_check(&mut self, id: u32, rt: &dyn Lv2Runtime) -> bool {
        let Some(&ipc_key) = self.derived.cond_ipc_keys.get(&id) else {
            return false;
        };
        let Some(slot) = ipc_key.checked_sub(CELLSYSUTIL_COND1_IPC_KEY_BASE) else {
            return false;
        };
        if slot >= u64::from(CELLSYSUTIL_SLOT_COUNT) {
            return false;
        }
        let Some(&base) = self.derived.system_seed_bases.get(&CELLSYSUTIL_SHM_IPC_KEY) else {
            return false;
        };
        let read_u32 = |addr: u32| read_be_u32(rt, u64::from(addr));
        let slot_base = base.wrapping_add(slot as u32 * CELLSYSUTIL_SLOT_STRIDE);
        let cursor = read_u32(slot_base.wrapping_add(CELLSYSUTIL_SLOT_CURSOR_OFFSET));
        let limit = read_u32(slot_base.wrapping_add(CELLSYSUTIL_SLOT_LIMIT_OFFSET));
        if let (Some(cursor), Some(limit)) = (cursor, limit) {
            if cursor < limit {
                self.obs.cond_ring_wakes = self.obs.cond_ring_wakes.wrapping_add(1);
                return true;
            }
        }
        false
    }

    fn note_system_ipc_cond_event(&mut self, id: u32, signal: bool) {
        let Some(&ipc_key) = self.derived.cond_ipc_keys.get(&id) else {
            return;
        };
        if !super::is_system_ipc_key(ipc_key) {
            return;
        }
        if signal {
            self.obs.system_ipc_witness.cond_signals += 1;
        } else {
            self.obs.system_ipc_witness.cond_waits += 1;
        }
        self.obs.system_ipc_witness.note_key(ipc_key);
    }

    /// Counts record-finish waits by cellSysutil ring slot.
    fn note_cond_park_after_seed(&mut self, id: u32) {
        let Some(&ipc_key) = self.derived.cond_ipc_keys.get(&id) else {
            return;
        };
        if let Some(slot) = ipc_key.checked_sub(CELLSYSUTIL_COND0_IPC_KEY_BASE) {
            if slot < u64::from(CELLSYSUTIL_SLOT_COUNT) {
                *self
                    .obs
                    .cond0_producer_waits_by_slot
                    .entry(slot)
                    .or_insert(0) += 1;
            }
        }
    }

    pub(super) fn dispatch_cond_wait(
        &mut self,
        id: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
    ) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if self.state.conds.lookup(id).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        self.note_system_ipc_cond_event(id, false);
        if self.cond_ring_wake_check(id, rt) {
            // On the console, a system process that CellGov does not run signals this wait.
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the system process that signals this condition variable",
            ));
            return Lv2Dispatch::immediate(0);
        }
        let entry = self
            .state
            .conds
            .lookup(id)
            .expect("cond presence checked just above");
        let mutex_id = entry.mutex_id();
        let mutex_kind = entry.mutex_kind();
        let discards = self.state.mutexes.recursion_discards_count();
        let release = match mutex_kind {
            CondMutexKind::Mutex => self.state.mutexes.release_and_wake_next(mutex_id, caller),
            CondMutexKind::LwMutex => {
                return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
            }
        };
        if self.state.mutexes.recursion_discards_count() != discards {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "the lock count of a recursive mutex after a wait",
            ));
        }
        let new_owner = match release {
            crate::sync_primitives::MutexRelease::Unknown => {
                return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
            }
            crate::sync_primitives::MutexRelease::NotOwner => {
                return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
            }
            crate::sync_primitives::MutexRelease::Freed => None,
            crate::sync_primitives::MutexRelease::Transferred { new_owner } => Some(new_owner),
        };
        let duplicate_site = if new_owner.is_some() {
            "cond_wait.Transferred.DuplicateWaiter"
        } else {
            "cond_wait.Freed.DuplicateWaiter"
        };
        if let Err(code) = self.cond_park_caller(id, caller, duplicate_site) {
            return Lv2Dispatch::immediate(code);
        }
        self.note_cond_park_after_seed(id);
        let reason = crate::dispatch::Lv2BlockReason::Cond {
            id,
            mutex_id,
            mutex_kind,
        };
        let pending = PendingResponse::CondWakeReacquire {
            mutex_id,
            mutex_kind,
        };
        let Some(new_owner) = new_owner else {
            return Lv2Dispatch::Block {
                reason,
                pending,
                effects: vec![],
            };
        };
        let woken_unit_ids = self
            .resolve_wake_thread(new_owner, "cond_wait.Transferred.new_owner")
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

    /// If `caller` already waits on the condition variable, report the invariant break at `duplicate_site`.
    fn cond_park_caller(
        &mut self,
        id: u32,
        caller: PpuThreadId,
        duplicate_site: &'static str,
    ) -> Result<(), u64> {
        match self.state.conds.enqueue_waiter(id, caller) {
            Ok(()) => Ok(()),
            Err(crate::sync_primitives::CondEnqueueError::UnknownId) => {
                Err(errno::CELL_ESRCH.into())
            }
            Err(crate::sync_primitives::CondEnqueueError::DuplicateWaiter) => {
                self.record_invariant_break(
                    duplicate_site,
                    format_args!("cond {id}: caller {caller:?} already on waiter list"),
                );
                Err(errno::CELL_EDEADLK.into())
            }
        }
    }

    pub(super) fn dispatch_cond_signal_all(&mut self, id: u32) -> Lv2Dispatch {
        self.note_system_ipc_cond_event(id, true);
        let Some(entry) = self.state.conds.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let mutex_id = entry.mutex_id();
        let mutex_kind = entry.mutex_kind();
        if !matches!(mutex_kind, CondMutexKind::Mutex) {
            return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
        }
        let wakers = self
            .state
            .conds
            .signal_all(id)
            .expect("cond looked up just above must still exist");
        if wakers.is_empty() {
            return Lv2Dispatch::immediate(0);
        }
        let mut woken_unit_ids: Vec<UnitId> = Vec::new();
        let mut response_updates: Vec<(UnitId, PendingResponse)> = Vec::new();
        for waker in wakers {
            let Some(unit) = self.resolve_wake_thread(waker, "cond_signal_all.waker") else {
                continue;
            };
            let (code, woken) = self.cond_reacquire_outcome(
                waker,
                mutex_id,
                ReacquireSites {
                    enqueue: "cond_signal_all.Contended.enqueue",
                    destroyed: "cond_signal_all.DestroyedMutex",
                },
            );
            if woken {
                wake_with(unit, code, &mut woken_unit_ids, &mut response_updates);
            } else {
                response_updates.push((unit, PendingResponse::ReturnCode { code }));
            }
        }
        Lv2Dispatch::WakeAndReturn {
            code: 0,
            woken_unit_ids,
            response_updates,
            effects: vec![],
        }
    }

    pub(super) fn dispatch_cond_signal_to(&mut self, id: u32, target_thread: u32) -> Lv2Dispatch {
        self.note_system_ipc_cond_event(id, true);
        let Some(entry) = self.state.conds.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let mutex_id = entry.mutex_id();
        let mutex_kind = entry.mutex_kind();
        if !matches!(mutex_kind, CondMutexKind::Mutex) {
            return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
        }
        let target = PpuThreadId::new(target_thread as u64);
        // Facts: `lv2.cond.signal_to_unknown_thread`.
        // No capture settles the `CELL_EPERM` below for a live thread that does not wait here.
        if self.state.ppu_threads.get(target).is_none() {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        }
        match self.state.conds.signal_to(id, target) {
            Ok(()) => {}
            Err(crate::sync_primitives::CondSignalToError::UnknownId) => {
                return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
            }
            Err(crate::sync_primitives::CondSignalToError::TargetNotWaiting) => {
                self.assume(Gap::not_modelled(
                    System::Lv2,
                    "a signal to a thread that does not wait",
                ));
                return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
            }
        }
        self.cond_reacquire_wake(target, mutex_id, false)
    }

    pub(super) fn dispatch_cond_signal(&mut self, id: u32) -> Lv2Dispatch {
        self.obs.cond_signal_dispatches = self.obs.cond_signal_dispatches.wrapping_add(1);
        if let Some(&ipc_key) = self.derived.cond_ipc_keys.get(&id) {
            *self
                .obs
                .cond_keyed_signal_counts
                .entry(ipc_key)
                .or_insert(0) += 1;
        }
        self.note_system_ipc_cond_event(id, true);
        let Some(entry) = self.state.conds.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        let mutex_id = entry.mutex_id();
        let mutex_kind = entry.mutex_kind();
        let Some(waker) = self.state.conds.signal_one(id) else {
            return Lv2Dispatch::immediate(0);
        };
        match mutex_kind {
            CondMutexKind::Mutex => self.cond_reacquire_wake(waker, mutex_id, false),
            CondMutexKind::LwMutex => Lv2Dispatch::immediate(errno::CELL_EPERM.into()),
        }
    }

    fn cond_reacquire_wake(
        &mut self,
        waker: PpuThreadId,
        mutex_id: u32,
        use_lwmutex: bool,
    ) -> Lv2Dispatch {
        self.obs.cond_reacquire_wake_calls = self.obs.cond_reacquire_wake_calls.wrapping_add(1);
        debug_assert!(!use_lwmutex, "lwmutex cond re-acquire not wired");
        let Some(waker_unit) = self.resolve_wake_thread(waker, "cond_reacquire_wake") else {
            return Lv2Dispatch::immediate(0u64);
        };
        let (code, woken) = self.cond_reacquire_outcome(
            waker,
            mutex_id,
            ReacquireSites {
                enqueue: "cond_reacquire_wake.Contended.enqueue",
                destroyed: "cond_reacquire_wake.DestroyedMutex",
            },
        );
        cond_wake_dispatch(waker_unit, code, woken)
    }

    /// Reports the wait result and whether the waiter can resume after a signal.
    ///
    /// The caller records the result even when the waiter joins the mutex waiter list.
    fn cond_reacquire_outcome(
        &mut self,
        waker: PpuThreadId,
        mutex_id: u32,
        sites: ReacquireSites,
    ) -> (u64, bool) {
        match self.state.mutexes.try_acquire(mutex_id, waker) {
            Some(crate::sync_primitives::MutexAcquire::Acquired) => (0, true),
            Some(crate::sync_primitives::MutexAcquire::Contended) => {
                let Err(err) = self.state.mutexes.enqueue_waiter(mutex_id, waker) else {
                    return (0, false);
                };
                self.record_invariant_break(
                    sites.enqueue,
                    format_args!(
                        "enqueue_waiter failed for mutex {mutex_id} waker {waker:?}: \
                         {err:?}; waking with ESRCH to avoid stranding"
                    ),
                );
                (errno::CELL_ESRCH.into(), true)
            }
            None => {
                self.record_invariant_break(
                    sites.destroyed,
                    format_args!("cond waiter {waker:?} references destroyed mutex {mutex_id}"),
                );
                (errno::CELL_ESRCH.into(), true)
            }
        }
    }
}

struct ReacquireSites {
    enqueue: &'static str,
    destroyed: &'static str,
}

/// Reads the effective IPC key from the condition variable attributes.
///
/// For process-private attributes, returns `Some(0)` without reading the IPC key word.
/// Returns `None` if a required read fails.
fn cond_attr_ipc_key(attr_ptr: u32, rt: &dyn Lv2Runtime) -> Option<u64> {
    use cellgov_ps3_abi::lv2::sync::cond_attribute as attr_layout;
    let base = u64::from(attr_ptr);
    if read_be_u32(rt, base + attr_layout::PSHARED_OFFSET as u64)? != SYS_SYNC_PROCESS_SHARED {
        return Some(0);
    }
    read_be_u64(rt, base + attr_layout::IPC_KEY_OFFSET as u64)
}

fn wake_with(
    unit: UnitId,
    code: u64,
    woken_unit_ids: &mut Vec<UnitId>,
    response_updates: &mut Vec<(UnitId, PendingResponse)>,
) {
    woken_unit_ids.push(unit);
    response_updates.push((unit, PendingResponse::ReturnCode { code }));
}

/// Records the wait result and includes a wake only when `woken` is true.
fn cond_wake_dispatch(unit: UnitId, code: u64, woken: bool) -> Lv2Dispatch {
    Lv2Dispatch::WakeAndReturn {
        code: 0u64,
        woken_unit_ids: if woken { vec![unit] } else { vec![] },
        response_updates: vec![(unit, PendingResponse::ReturnCode { code })],
        effects: vec![],
    }
}

#[cfg(test)]
#[path = "tests/cond_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/cond_pshared_console_tests.rs"]
mod cond_pshared_console_tests;
