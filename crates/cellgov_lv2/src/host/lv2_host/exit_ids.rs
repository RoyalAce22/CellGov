//! The kernel ids an exited process held, and the objects behind them.

use std::collections::BTreeSet;

use cellgov_ps3_abi::lv2::kernel_id::{class_of, SHARED_MEMORY_CLASS, SHARED_MEMORY_EXT_CLASS};
use cellgov_ps3_abi::lv2::process::{
    SYS_COND_OBJECT, SYS_EVENT_FLAG_OBJECT, SYS_EVENT_PORT_OBJECT, SYS_EVENT_QUEUE_OBJECT,
    SYS_LWCOND_OBJECT, SYS_LWMUTEX_OBJECT, SYS_MUTEX_OBJECT, SYS_RWLOCK_OBJECT,
    SYS_SEMAPHORE_OBJECT, SYS_TIMER_OBJECT,
};

use crate::ppu_thread::PpuThreadId;

use super::model::Lv2Host;

macro_rules! has_waiters {
    ($table:expr, $id:expr) => {
        $table
            .lookup($id)
            .is_some_and(|entry| !entry.waiters().is_empty())
    };
}

impl Lv2Host {
    /// Release the kernel ids of an exited process and remove their objects.
    ///
    /// The following objects keep their ids:
    ///
    /// - An object under an IPC key or a shared-memory segment that a window still maps.
    /// - An object that a thread from another process holds or waits on.
    /// - A configuration or USB handle, since closure notifies other processes.
    ///
    /// The host counts retained ids in `process_exit_retained_ids`.
    /// If exit removes the RSX context's event queue, it also releases the context and its
    /// window.
    pub(in crate::host) fn release_process_ids(&mut self, pid: u32) {
        let threads = self.threads_of_process(pid);
        let rsx_queue = self
            .state
            .rsx_context
            .allocated
            .then_some(self.state.rsx_context.event_queue_id);
        for id in self.state.kernel_ids.held_by_owner(pid) {
            if self.drop_exited_object(id, &threads) {
                self.release_id(id);
                if Some(id) == rsx_queue {
                    self.state.rsx_context = crate::host::rsx::SysRsxContext::new();
                }
            } else {
                self.obs.process_exit_retained_ids += 1;
            }
        }
    }

    /// Remove the object that `id` names, if no surviving process still needs it.
    /// Every live id of these classes has an object. If one is absent, the caller still releases
    /// the id.
    fn drop_exited_object(&mut self, id: u32, threads: &BTreeSet<PpuThreadId>) -> bool {
        let state = &mut self.state;
        let derived = &mut self.derived;
        let found = match class_of(id) {
            SYS_MUTEX_OBJECT => {
                let held_outside = state.mutexes.lookup(id).is_some_and(|m| {
                    !m.waiters().is_empty() || m.owner().is_some_and(|o| !threads.contains(&o))
                });
                if held_outside {
                    return false;
                }
                state.mutexes.destroy_abandoned(id).is_some()
            }
            SYS_COND_OBJECT => {
                if derived.cond_ipc_keys.contains_key(&id) || has_waiters!(state.conds, id) {
                    return false;
                }
                state.conds.destroy(id).is_some()
            }
            SYS_LWMUTEX_OBJECT => {
                if has_waiters!(state.lwmutexes, id) {
                    return false;
                }
                state.lwmutexes.destroy(id).is_some()
            }
            SYS_LWCOND_OBJECT => {
                if has_waiters!(state.lwconds, id) {
                    return false;
                }
                let found = state.lwconds.destroy(id).is_some();
                if found {
                    state.process_counts.lwcond_dec();
                }
                found
            }
            SYS_SEMAPHORE_OBJECT => {
                if has_waiters!(state.semaphores, id) {
                    return false;
                }
                state.semaphores.destroy(id).is_some()
            }
            SYS_EVENT_FLAG_OBJECT => {
                if has_waiters!(state.event_flags, id) {
                    return false;
                }
                state.event_flags.destroy(id).is_some()
            }
            SYS_EVENT_QUEUE_OBJECT => {
                if derived.event_queue_ipc_keys.contains_key(&id)
                    || has_waiters!(state.event_queues, id)
                {
                    return false;
                }
                let found = state.event_queues.destroy(id).is_some();
                state.event_ports.unbind_queue(id);
                state.groups.unbind_event_queue(id);
                found
            }
            SYS_EVENT_PORT_OBJECT => {
                let bound = state
                    .event_ports
                    .lookup(id)
                    .and_then(|p| p.queue())
                    .is_some();
                if bound && state.event_ports.disconnect(id).is_err() {
                    return false;
                }
                let found = state.event_ports.destroy(id).is_ok();
                if found {
                    state.process_counts.event_port_dec();
                }
                found
            }
            SYS_TIMER_OBJECT => state.process_counts.timer_remove(id),
            SYS_RWLOCK_OBJECT => state.process_counts.rwlock_remove(id),
            SHARED_MEMORY_CLASS | SHARED_MEMORY_EXT_CLASS => {
                let Some(found) = self.drop_exited_shared_memory(id) else {
                    return false;
                };
                found
            }
            _ => return false,
        };
        if !found {
            self.log_invariant_break(
                "process.exit_id_without_object",
                format_args!(
                    "exit released live kernel id {id:#x}, which names no object; \
                     the id table and the object tables diverged"
                ),
            );
        }
        true
    }

    /// Remove the shared-memory handle that `id` names.
    /// Returns `None` if an IPC key names the handle or a window still holds the segment.
    /// Otherwise the result indicates whether a handle was present.
    fn drop_exited_shared_memory(&mut self, id: u32) -> Option<bool> {
        if self
            .state
            .mmapper_ipc
            .iter()
            .any(|(_, &mem_id)| mem_id == id)
        {
            return None;
        }
        let Some(handle) = self.state.mmapper_handles.get(id) else {
            return Some(false);
        };
        if self.mmapper_segment_busy(id, handle) {
            return None;
        }
        self.state.mmapper_handles.remove(id);
        Some(true)
    }
}

#[cfg(test)]
#[path = "tests/exit_ids_tests.rs"]
mod tests;
