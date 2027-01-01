//! LV2 dispatch for lightweight mutexes. The kernel tracks a signal flag and a FIFO sleep queue.
//! The `sys_lwmutex_t` in user space holds the owner, recursion count, and waiter count.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::process::SYS_LWMUTEX_OBJECT;
use cellgov_ps3_abi::lv2::sync::SYS_SYNC_FIFO;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::Lv2Host;
use cellgov_time::GuestTicks;

impl Lv2Host {
    /// Creates a lightweight mutex whose sleepers wake in FIFO order, whatever `protocol` is.
    pub(super) fn dispatch_lwmutex_create(
        &mut self,
        id_ptr: u32,
        protocol: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        let Some(id) = self.alloc_id(requester, SYS_LWMUTEX_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        if !self.state.lwmutexes.create_with_id(id) {
            self.release_id(id);
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        if protocol != SYS_SYNC_FIFO {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a lightweight mutex protocol other than FIFO",
            ));
        }
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    /// `sys_lwmutex_lock` (97).
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown id.
    /// - `CELL_EDEADLK` for a caller already parked on the sleep queue.
    ///   An owner re-lock never enters the kernel.
    pub(super) fn dispatch_lwmutex_lock(
        &mut self,
        id: u32,
        mutex_ptr: u32,
        requester: UnitId,
    ) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self.state.lwmutexes.acquire_or_enqueue(id, caller) {
            crate::sync_primitives::LwMutexAcquireOrEnqueue::Unknown => {
                self.obs.lwmutex_unknown_lock_count =
                    self.obs.lwmutex_unknown_lock_count.wrapping_add(1);
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::LwMutexAcquireOrEnqueue::Acquired => Lv2Dispatch::immediate(0),
            crate::sync_primitives::LwMutexAcquireOrEnqueue::WouldDeadlock => {
                Lv2Dispatch::immediate(errno::CELL_EDEADLK.into())
            }
            crate::sync_primitives::LwMutexAcquireOrEnqueue::Enqueued => Lv2Dispatch::Block {
                reason: crate::dispatch::Lv2BlockReason::LwMutex { id },
                pending: PendingResponse::LwMutexWake {
                    mutex_ptr,
                    caller: caller.raw() as u32,
                },
                effects: vec![],
            },
        }
    }

    pub(super) fn dispatch_lwmutex_trylock(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self.state.lwmutexes.try_acquire(id, caller) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(crate::sync_primitives::LwMutexAcquire::Acquired) => Lv2Dispatch::immediate(0),
            Some(crate::sync_primitives::LwMutexAcquire::Contended) => {
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
        }
    }

    /// `sys_lwmutex_unlock` (98).
    ///
    /// For a known mutex, the kernel accepts an unlock from any known thread.
    pub(super) fn dispatch_lwmutex_unlock(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self.state.lwmutexes.release_and_wake_next(id, caller) {
            crate::sync_primitives::LwMutexRelease::Unknown => {
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::LwMutexRelease::Signaled => Lv2Dispatch::immediate(0),
            crate::sync_primitives::LwMutexRelease::Transferred { new_owner } => {
                match self.resolve_wake_thread(new_owner, "lwmutex_unlock.Transferred") {
                    Some(unit) => Lv2Dispatch::WakeAndReturn {
                        code: 0,
                        woken_unit_ids: vec![unit],
                        response_updates: vec![],
                        effects: vec![],
                    },
                    None => Lv2Dispatch::immediate(0),
                }
            }
        }
    }

    pub(super) fn dispatch_lwmutex_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.lwmutexes.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        // User-space ownership does not prevent the kernel from destroying the mutex.
        if !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        self.state.lwmutexes.destroy(id);
        self.release_id(id);
        Lv2Dispatch::immediate(0)
    }
}

#[cfg(test)]
#[path = "tests/lwmutex_tests.rs"]
mod tests;
