//! Tracks live object counts for
//! [`sys_process_get_number_of_object`](crate::host::Lv2Host::dispatch_process_get_number_of_object).

use cellgov_ps3_abi::lv2::process::{
    ProcessObjectClassId, SYS_COND_OBJECT, SYS_EVENT_FLAG_OBJECT, SYS_EVENT_PORT_OBJECT,
    SYS_EVENT_QUEUE_OBJECT, SYS_FS_FD_OBJECT, SYS_LWCOND_OBJECT, SYS_LWMUTEX_OBJECT,
    SYS_MUTEX_OBJECT, SYS_RWLOCK_OBJECT, SYS_SEMAPHORE_OBJECT, SYS_TIMER_OBJECT,
};

use crate::host::Lv2Host;

/// Counts and ids for object classes without a primary store.
/// The event-port count mirrors its primary table. The counters enter [`Lv2Host::sync_partial`].
#[derive(Debug, Clone, Default)]
pub(in crate::host) struct ProcessCounts {
    /// Live `sys_timer_create` ids. `sys_timer_destroy` answers ESRCH
    /// for any other id.
    timers: std::collections::BTreeSet<u32>,
    /// Live `sys_rwlock_create` ids. `sys_rwlock_destroy` answers
    /// ESRCH for any other id.
    rwlocks: std::collections::BTreeSet<u32>,
    /// Mirrors the live count of the `event_ports` table.
    /// Dispatch increments after create and decrements after successful destroy.
    event_port: u32,
    lwcond: u32,
    /// Live count of file descriptors opened via `sys_fs_open`;
    /// feeds the `SYS_FS_FD_OBJECT` (0x73) query.
    fs_fd: u32,
}

/// Each counter has one lane. Fields 6 and 7 hold the live rwlock and timer ids in ascending
/// order.
impl cellgov_mem::lanes::LaneValue for ProcessCounts {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        let Self {
            timers,
            rwlocks,
            event_port,
            lwcond,
            fs_fd,
        } = self;
        let timer = timers.len() as u32;
        let rwlock = rwlocks.len() as u32;
        for (field, counter) in (1..).zip([&timer, &rwlock, event_port, lwcond, fs_fd]) {
            lanes.lane(field, 0, u64::from(*counter));
        }
        for (slot, id) in rwlocks.iter().enumerate() {
            lanes.lane(6, slot as u64, u64::from(*id));
        }
        for (slot, id) in timers.iter().enumerate() {
            lanes.lane(7, slot as u64, u64::from(*id));
        }
    }
}

impl ProcessCounts {
    pub(in crate::host) fn new() -> Self {
        Self::default()
    }

    /// The counters' term of the sync-state sum, computed on read.
    pub(in crate::host) fn sync_term(&self) -> u128 {
        cellgov_mem::lanes::value_term(cellgov_mem::lanes::source::PROCESS_COUNTS, 0, self)
    }

    pub(in crate::host) fn timer_insert(&mut self, id: u32) {
        self.timers.insert(id);
    }

    /// Remove `id`, and tell whether it was live.
    pub(in crate::host) fn timer_remove(&mut self, id: u32) -> bool {
        self.timers.remove(&id)
    }

    pub(in crate::host) fn rwlock_insert(&mut self, id: u32) {
        self.rwlocks.insert(id);
    }

    /// Remove `id`, and tell whether it was live.
    pub(in crate::host) fn rwlock_remove(&mut self, id: u32) -> bool {
        self.rwlocks.remove(&id)
    }

    pub(in crate::host) fn event_port_inc(&mut self) {
        self.event_port = self.event_port.saturating_add(1);
    }

    pub(in crate::host) fn event_port_dec(&mut self) {
        self.event_port = self.event_port.saturating_sub(1);
    }

    pub(in crate::host) fn lwcond_inc(&mut self) {
        self.lwcond = self.lwcond.saturating_add(1);
    }

    pub(in crate::host) fn lwcond_dec(&mut self) {
        self.lwcond = self.lwcond.saturating_sub(1);
    }

    /// Count a successful file open. The count persists across `sys_fs_close`.
    ///
    /// Facts: `lv2.process.fd_count_after_close`.
    pub(in crate::host) fn fs_fd_inc(&mut self) {
        self.fs_fd = self.fs_fd.saturating_add(1);
    }

    /// Count active objects of a `SYS_*_OBJECT` class.
    /// The host supplies counts for its primary tables. An unmodeled class reports zero.
    pub(in crate::host) fn count_for_class(
        &self,
        class_id: ProcessObjectClassId,
        host: &Lv2Host,
    ) -> u32 {
        match class_id {
            SYS_MUTEX_OBJECT => host.state.mutexes.len() as u32,
            SYS_COND_OBJECT => host.state.conds.len() as u32,
            SYS_RWLOCK_OBJECT => self.rwlocks.len() as u32,
            SYS_EVENT_PORT_OBJECT => self.event_port,
            SYS_TIMER_OBJECT => self.timers.len() as u32,
            SYS_EVENT_QUEUE_OBJECT => host.state.event_queues.len() as u32,
            SYS_LWMUTEX_OBJECT => host.state.lwmutexes.len() as u32,
            SYS_SEMAPHORE_OBJECT => host.state.semaphores.len() as u32,
            SYS_LWCOND_OBJECT => self.lwcond,
            SYS_FS_FD_OBJECT => self.fs_fd,
            SYS_EVENT_FLAG_OBJECT => host.state.event_flags.len() as u32,
            _ => 0,
        }
    }
}

#[cfg(test)]
#[path = "tests/counts_tests.rs"]
mod tests;
