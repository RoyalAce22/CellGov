//! LV2 dispatch for counting semaphores. The count cannot exceed the maximum.
//! A post gives permits to parked waiters before it adds any remaining permits to the count.
//! Any check order that the facts below do not state is CellGov's own.
//!
//! Facts: `topic:lv2.semaphore.host_dispatch`.

use cellgov_diag::{Gap, System};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv2::errno;
use cellgov_ps3_abi::lv2::process::SYS_SEMAPHORE_OBJECT;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::host::diagnostics::wake_or_ok;
use crate::host::guest_struct::GuestStruct;
use crate::host::{Lv2Host, Lv2Runtime};
use cellgov_time::GuestTicks;

impl Lv2Host {
    #[allow(
        clippy::too_many_arguments,
        reason = "request payload plus the dispatch tick"
    )]
    pub(super) fn dispatch_semaphore_create(
        &mut self,
        id_ptr: u32,
        attr_ptr: u32,
        initial: i32,
        max: i32,
        requester: UnitId,
        rt: &dyn Lv2Runtime,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // An unreadable attribute block takes precedence over invalid bounds.
        // Invalid bounds take precedence over a null ID pointer.
        if attr_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        use cellgov_ps3_abi::lv2::sync::semaphore_attribute as attr_layout;
        let Some(attr) = GuestStruct::read(rt, attr_ptr as u64, attr_layout::SIZE as usize) else {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        };
        let protocol = attr.u32_at(attr_layout::PROTOCOL_OFFSET);
        use cellgov_ps3_abi::lv2::sync::{
            SYS_SYNC_FIFO, SYS_SYNC_NOT_PROCESS_SHARED, SYS_SYNC_PRIORITY, SYS_SYNC_PROCESS_SHARED,
        };
        if protocol != SYS_SYNC_FIFO && protocol != SYS_SYNC_PRIORITY {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        let pshared = attr.u32_at(attr_layout::PSHARED_OFFSET);
        if pshared != SYS_SYNC_PROCESS_SHARED && pshared != SYS_SYNC_NOT_PROCESS_SHARED {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if max <= 0 || initial > max {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        if id_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let Some(id) = self.alloc_id(requester, SYS_SEMAPHORE_OBJECT) else {
            return Lv2Dispatch::immediate(errno::CELL_EAGAIN.into());
        };
        match self.state.semaphores.create_with_id(id, initial, max) {
            Ok(()) if pshared == SYS_SYNC_PROCESS_SHARED => self.assume(Gap::not_modelled(
                System::Lv2,
                "a semaphore that processes share",
            )),
            // CellGov wakes the waiters in FIFO order.
            Ok(()) if protocol == SYS_SYNC_PRIORITY => self.assume(Gap::not_modelled(
                System::Lv2,
                "a semaphore that wakes by priority",
            )),
            Ok(()) => {}
            Err(crate::sync_primitives::SemaphoreCreateError::IdCollision(_)) => {
                // In debug builds, the table asserts before it can return this collision.
                // `CELL_ENOMEM` is CellGov's own choice.
                self.release_id(id);
                return Lv2Dispatch::immediate(errno::CELL_ENOMEM.into());
            }
            Err(crate::sync_primitives::SemaphoreCreateError::InvalidBounds) => {
                self.release_id(id);
                return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
            }
        }
        self.immediate_write_u32(id, id_ptr, requester, tick)
    }

    pub(super) fn dispatch_semaphore_destroy(&mut self, id: u32) -> Lv2Dispatch {
        let Some(entry) = self.state.semaphores.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if !entry.waiters().is_empty() {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        self.state.semaphores.destroy(id);
        self.release_id(id);
        Lv2Dispatch::immediate(0)
    }

    pub(super) fn dispatch_semaphore_wait(&mut self, id: u32, requester: UnitId) -> Lv2Dispatch {
        let Some(caller) = self.state.ppu_threads.thread_id_for_unit(requester) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        match self.state.semaphores.try_wait(id) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(crate::sync_primitives::SemaphoreWait::Acquired) => Lv2Dispatch::immediate(0),
            Some(crate::sync_primitives::SemaphoreWait::Empty) => {
                match self.state.semaphores.enqueue_waiter(id, caller) {
                    Ok(()) => {}
                    // The preceding check establishes that the ID exists.
                    // A parked caller cannot call wait again. `CELL_ESRCH` is
                    // CellGov's own choice for that case.
                    Err(
                        crate::sync_primitives::SemaphoreEnqueueError::UnknownId
                        | crate::sync_primitives::SemaphoreEnqueueError::DuplicateWaiter,
                    ) => {
                        return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
                    }
                }
                Lv2Dispatch::Block {
                    reason: crate::dispatch::Lv2BlockReason::Semaphore { id },
                    pending: PendingResponse::ReturnCode { code: 0 },
                    effects: vec![],
                }
            }
        }
    }

    pub(super) fn dispatch_semaphore_trywait(&mut self, id: u32) -> Lv2Dispatch {
        match self.state.semaphores.try_wait(id) {
            None => Lv2Dispatch::immediate(errno::CELL_ESRCH.into()),
            Some(crate::sync_primitives::SemaphoreWait::Acquired) => Lv2Dispatch::immediate(0),
            Some(crate::sync_primitives::SemaphoreWait::Empty) => {
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
        }
    }

    pub(super) fn dispatch_semaphore_get_value(
        &mut self,
        id: u32,
        out_ptr: u32,
        requester: UnitId,
        tick: GuestTicks,
    ) -> Lv2Dispatch {
        // An unknown ID takes precedence over a null output pointer.
        let Some(entry) = self.state.semaphores.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if out_ptr == 0 {
            return Lv2Dispatch::immediate(errno::CELL_EFAULT.into());
        }
        let count = entry.count() as u32;
        self.immediate_write_u32(count, out_ptr, requester, tick)
    }

    pub(super) fn dispatch_semaphore_post(&mut self, id: u32, val: i32) -> Lv2Dispatch {
        // An unknown ID takes precedence over an invalid post count.
        let Some(entry) = self.state.semaphores.lookup(id) else {
            return Lv2Dispatch::immediate(errno::CELL_ESRCH.into());
        };
        if val <= 0 {
            return Lv2Dispatch::immediate(errno::CELL_EINVAL.into());
        }
        // A negative count can make `max - count` exceed the range of `i32`.
        let waiters_len = entry.waiters().len() as i64;
        let leftover = (i64::from(val) - waiters_len).max(0);
        if leftover > i64::from(entry.max()) - i64::from(entry.count()) {
            return Lv2Dispatch::immediate(errno::CELL_EBUSY.into());
        }
        match self.state.semaphores.post_and_wake_n(id, val as u32) {
            crate::sync_primitives::SemaphorePostN::Unknown => {
                Lv2Dispatch::immediate(errno::CELL_ESRCH.into())
            }
            crate::sync_primitives::SemaphorePostN::OverMax => {
                Lv2Dispatch::immediate(errno::CELL_EBUSY.into())
            }
            crate::sync_primitives::SemaphorePostN::Posted { woken, .. } => {
                let woken = woken.into_iter().map(|tid| (tid, None));
                wake_or_ok(self.collect_wakes("semaphore_post.Woke", woken), vec![])
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/semaphore_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/semaphore_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/semaphore_negative_initial_console_tests.rs"]
mod negative_initial_console_tests;
