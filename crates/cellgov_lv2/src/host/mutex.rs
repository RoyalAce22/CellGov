//! Dispatches LV2 mutex calls.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::process::SYS_MUTEX_OBJECT;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::guest_struct::GuestStruct;
use crate::host::{Lv2Host, Lv2Runtime};
use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::MutexAttrs;
use cellgov_time::GuestTicks;

impl Lv2Host {
    pub(super) fn dispatch_mutex_create(
        &mut self,
        id_ptr: u32,
        attr_ptr: u32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        if id_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        if attr_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        use cellgov_ps3_abi::lv2::sync::mutex_attribute as attr_layout;
        let Some(attr) = GuestStruct::read(rt, attr_ptr as u64, attr_layout::SIZE as usize) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let attrs = match self.mutex_attrs_from(&attr) {
            Ok(attrs) => attrs,
            Err(code) => return Lv2Dispatch::immediate(code),
        };
        let Some(id) = self.alloc_id(requester, SYS_MUTEX_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        if self.state.mutexes.create_with_id(id, attrs).is_err() {
            self.release_id(id);
            return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
        }
        if attrs.process_shared {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a mutex that processes share",
            ));
        }
        // CellGov wakes the waiters in FIFO order.
        if attrs.protocol != cellgov_ps3_abi::lv2::sync::SYS_SYNC_FIFO {
            self.assume(Gap::not_modelled(
                System::Lv2,
                "a mutex that wakes by priority",
            ));
        }
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    fn mutex_attrs_from(&mut self, attr: &GuestStruct<'_>) -> Result<MutexAttrs, u64> {
        use cellgov_ps3_abi::lv2::sync::mutex_attribute as attr_layout;
        let protocol = attr.u32_at(attr_layout::PROTOCOL_OFFSET);
        let recursive_raw = attr.u32_at(attr_layout::RECURSIVE_OFFSET);
        let pshared = attr.u32_at(attr_layout::PSHARED_OFFSET);
        // CellGov accepts any value in the adaptive word.
        // Facts: `lv2.mutex.create_adaptive_word`.
        match protocol {
            cellgov_ps3_abi::lv2::sync::SYS_SYNC_FIFO
            | cellgov_ps3_abi::lv2::sync::SYS_SYNC_PRIORITY => {}
            cellgov_ps3_abi::lv2::sync::SYS_SYNC_PRIORITY_INHERIT => {}
            _ => return Err(errno::CELL_EINVAL.into()),
        }
        match recursive_raw {
            cellgov_ps3_abi::lv2::sync::SYS_SYNC_RECURSIVE
            | cellgov_ps3_abi::lv2::sync::SYS_SYNC_NOT_RECURSIVE => {}
            _ => return Err(errno::CELL_EINVAL.into()),
        }
        match pshared {
            cellgov_ps3_abi::lv2::sync::SYS_SYNC_PROCESS_SHARED => {
                let ipc_key = attr.u64_at(attr_layout::IPC_KEY_OFFSET);
                let flags = attr.u32_at(attr_layout::FLAGS_OFFSET);
                if ipc_key == 0 || !(1..=3).contains(&flags) {
                    return Err(errno::CELL_EINVAL.into());
                }
                // CellGov has no mutex IPC-key registry. Each accepted create adds a process-local entry.
                self.log_invariant_break(
                    "mutex.pshared_attach_unmodeled",
                    format_args!(
                        "sys_mutex_create with pshared ipc_key {ipc_key:#x} \
                         flags {flags}: created process-local"
                    ),
                );
            }
            cellgov_ps3_abi::lv2::sync::SYS_SYNC_NOT_PROCESS_SHARED => {}
            _ => return Err(errno::CELL_EINVAL.into()),
        }
        Ok(MutexAttrs {
            priority_policy: protocol,
            recursive: recursive_raw == cellgov_ps3_abi::lv2::sync::SYS_SYNC_RECURSIVE,
            protocol,
            process_shared: pshared == cellgov_ps3_abi::lv2::sync::SYS_SYNC_PROCESS_SHARED,
        })
    }

    /// Returns `None` and records an invariant break if `requester` has no PPU thread record.
    fn mutex_caller(&mut self, id: u32, requester: UnitId) -> Option<PpuThreadId> {
        let caller = self.state.ppu_threads.thread_id_for_unit(requester);
        if caller.is_none() {
            self.log_invariant_break(
                "dispatch.mutex_caller_without_thread_record",
                format_args!("mutex 0x{id:08x}: unit {requester:?} has no PPU thread record"),
            );
        }
        caller
    }

    /// Destroys a mutex and releases its ID.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown ID.
    /// - `CELL_EBUSY` while the mutex has an owner or a waiter.
    /// - `CELL_EPERM` while a condition variable binding remains.
    ///   No capture orders this check against `CELL_EBUSY`.
    ///   See also [`MutexTable::bind_cond`](crate::sync_primitives::MutexTable::bind_cond).
    ///
    /// Facts: `lv2.mutex.destroy_shared_cond_binding`.
    pub(super) fn dispatch_mutex_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.mutexes.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if entry.owner().is_some() || !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        if entry.has_cond_binding() {
            return Lv2Dispatch::immediate(errno::CELL_EPERM.into());
        }
        self.state.mutexes.destroy(id);
        self.release_id(id);
        Lv2Dispatch::immediate(0)
    }

    pub(super) fn dispatch_mutex_lock(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.mutex_caller(id, requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self.state.mutexes.acquire_or_enqueue(id, caller) {
            crate::sync_primitives::MutexAcquireOrEnqueue::Unknown => {
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::MutexAcquireOrEnqueue::Acquired
            | crate::sync_primitives::MutexAcquireOrEnqueue::Recursed => Lv2Dispatch::immediate(0),
            crate::sync_primitives::MutexAcquireOrEnqueue::CountSaturated => {
                Lv2Dispatch::immediate(errno::CELL_EKRESOURCE.into())
            }
            crate::sync_primitives::MutexAcquireOrEnqueue::WouldDeadlock => {
                Lv2Dispatch::immediate(errno::CELL_EDEADLK.into())
            }
            crate::sync_primitives::MutexAcquireOrEnqueue::Enqueued => Lv2Dispatch::Block {
                reason: crate::dispatch::Lv2BlockReason::Mutex { id },
                pending: PendingResponse::ReturnCode { code: 0 },
                effects: vec![],
            },
        }
    }

    /// Tries to acquire a mutex without parking the caller.
    ///
    /// # Errors
    ///
    /// - `CELL_ESRCH` for an unknown ID.
    /// - `CELL_EDEADLK` when the caller already holds a non-recursive mutex.
    /// - `CELL_EBUSY` while another thread holds it.
    ///
    /// Facts: `lv2.mutex.trylock_nonrecursive_owner`.
    pub(super) fn dispatch_mutex_trylock(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.mutex_caller(id, requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if self
            .state
            .mutexes
            .lookup(id)
            .is_some_and(|m| m.owner() == Some(caller) && !m.attrs().recursive)
        {
            return Lv2Dispatch::immediate(errno::CELL_EDEADLK.into());
        }
        match self.state.mutexes.try_acquire(id, caller) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(crate::sync_primitives::MutexAcquire::Acquired) => Lv2Dispatch::immediate(0),
            Some(crate::sync_primitives::MutexAcquire::Contended) => {
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
        }
    }

    pub(super) fn dispatch_mutex_unlock(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.mutex_caller(id, requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        // If nested holds remain, the thread keeps ownership.
        if self.state.mutexes.unlock_decrement(id, caller) {
            return Lv2Dispatch::immediate(0);
        }
        match self.state.mutexes.release_and_wake_next(id, caller) {
            crate::sync_primitives::MutexRelease::Unknown => {
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::MutexRelease::NotOwner => {
                self.obs.mutex_unlock_not_owner_count += 1;
                Lv2Dispatch::immediate(errno::CELL_EPERM.into())
            }
            crate::sync_primitives::MutexRelease::Freed => Lv2Dispatch::immediate(0),
            crate::sync_primitives::MutexRelease::Transferred { new_owner } => {
                match self.resolve_wake_thread(new_owner, "mutex_unlock.Transferred") {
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
}

#[cfg(test)]
#[path = "tests/mutex_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mutex_adaptive_tests.rs"]
mod adaptive_tests;

#[cfg(test)]
#[path = "tests/mutex_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/mutex_cond_rwlock_console_tests.rs"]
mod cond_rwlock_console_tests;

#[cfg(test)]
#[path = "tests/sync_attr_console_tests.rs"]
mod sync_attr_console_tests;

#[cfg(test)]
#[path = "tests/mutex_shared_cond_destroy_console_tests.rs"]
mod shared_cond_destroy_console_tests;
