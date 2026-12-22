//! Process binding, exit, and the waiter purge an exit runs.

use super::model::Lv2Host;

impl Lv2Host {
    /// Binds a unit to a spawned process.
    /// The runtime calls this after it registers the child's primary thread.
    ///
    /// The host records an invariant break and keeps the new binding in either case:
    ///
    /// - The pid is unknown.
    /// - The unit already has a binding to a different pid.
    pub fn bind_unit_process(&mut self, unit: cellgov_event::UnitId, pid: u32) {
        if self.state.processes.get(pid).is_none() {
            self.log_invariant_break(
                "process.bind_to_unknown_pid",
                format_args!(
                    "bind_unit_process({unit:?}, {pid:#x}): pid not in the \
                     process table; binding recorded anyway"
                ),
            );
        }
        let prior = self
            .state
            .processes
            .unit_bindings()
            .find(|(u, _)| *u == unit)
            .map(|(_, p)| *p);
        if let Some(prev) = prior {
            if prev != pid {
                self.log_invariant_break(
                    "process.unit_rebound",
                    format_args!(
                        "bind_unit_process({unit:?}, {pid:#x}): unit already \
                         bound to {prev:#x}; rebinding"
                    ),
                );
            }
        }
        self.state.processes.bind_unit(unit, pid);
    }

    /// The pid `unit` belongs to (boot pid when unbound).
    pub fn process_of_unit(&self, unit: cellgov_event::UnitId) -> u32 {
        self.state.processes.process_of_unit(unit)
    }

    /// Units bound to `pid`, in unit-id order.
    pub fn units_of_process(&self, pid: u32) -> Vec<cellgov_event::UnitId> {
        self.state.processes.units_of(pid)
    }

    /// Purges waiters so no queue grants a resource to a thread the runtime finished at exit.
    /// This is CellGov's rule. No capture shows what the console does with these waiters.
    /// See [`Self::witness_retained_mutex_owners`] for mutexes these threads still own.
    fn purge_exited_process_waiters(&mut self, pid: u32) {
        let threads = self.threads_of_process(pid);
        if threads.is_empty() {
            return;
        }
        let purges: [(&'static str, usize); 10] = [
            ("mutex", self.state.mutexes.purge_waiters_of(&threads).len()),
            (
                "lwmutex",
                self.state.lwmutexes.purge_waiters_of(&threads).len(),
            ),
            ("cond", self.state.conds.purge_waiters_of(&threads).len()),
            (
                "lwcond",
                self.state.lwconds.purge_waiters_of(&threads).len(),
            ),
            (
                "semaphore",
                self.state.semaphores.purge_waiters_of(&threads).len(),
            ),
            (
                "equeue",
                self.state.event_queues.purge_waiters_of(&threads).len(),
            ),
            (
                "eflag",
                self.state.event_flags.purge_waiters_of(&threads).len(),
            ),
            (
                "join",
                self.state.ppu_threads.purge_join_waiters_of(&threads).len(),
            ),
            ("uart", self.state.uart.purge_readers_of(&threads).len()),
            ("usbd", self.state.usbd.purge_waiters_of(&threads).len()),
        ];
        for (primitive, count) in purges {
            if count > 0 {
                *self
                    .obs
                    .process_exit_waiter_purges
                    .entry(primitive)
                    .or_insert(0) += count as u64;
            }
        }
    }

    /// The PPU threads of process `pid`.
    pub(in crate::host) fn threads_of_process(
        &self,
        pid: u32,
    ) -> std::collections::BTreeSet<crate::ppu_thread::PpuThreadId> {
        self.state
            .processes
            .units_of(pid)
            .into_iter()
            .filter_map(|unit| self.state.ppu_threads.thread_id_for_unit(unit))
            .collect()
    }

    /// Counts mutexes that threads of the exited process `pid` still own.
    /// The object namespace does not record the creator for the retained mutexes.
    fn witness_retained_mutex_owners(&mut self, pid: u32) {
        let threads = self.threads_of_process(pid);
        if threads.is_empty() {
            return;
        }
        let orphaned = self.state.mutexes.ids_owned_by(&threads);
        if !orphaned.is_empty() {
            self.obs.process_exit_retained_mutex_owners += orphaned.len() as u64;
            // A guest can exit while it holds a mutex.
            self.log_invariant_break(
                "process.exit_retained_mutex_owner",
                format_args!(
                    "pid {pid:#x} exited owning mutex ids {orphaned:?}; ownership retained \
                     until exit-time collection lands, survivors that lock these park \
                     forever"
                ),
            );
        }
    }

    /// Records the first exit status of `pid` for later `sys_process_get_status` polls.
    /// A second call records an invariant break and keeps the first status.
    ///
    /// On the first exit, the host:
    ///
    /// - Purges waiters.
    /// - Releases mmapper resources and kernel ids.
    /// - Counts retained mutex owners.
    pub fn mark_process_exited(&mut self, pid: u32, status: i32) {
        match self.state.processes.get(pid).map(|entry| entry.exit_status) {
            None => self.log_invariant_break(
                "process.exit_of_unknown_pid",
                format_args!(
                    "mark_process_exited({pid:#x}, {status}): pid not in the \
                     process table; exit status dropped"
                ),
            ),
            Some(Some(prev)) => self.log_invariant_break(
                "process.double_exit",
                format_args!(
                    "mark_process_exited({pid:#x}, {status}): exit status \
                     {prev} already recorded; first status kept"
                ),
            ),
            Some(None) => {
                self.state
                    .processes
                    .get_mut(pid)
                    .expect("entry present just above")
                    .exit_status = Some(status);
                self.purge_exited_process_waiters(pid);
                self.release_process_mmapper(pid);
                self.release_process_ids(pid);
                self.witness_retained_mutex_owners(pid);
            }
        }
    }

    /// If the runtime cannot load the child image, removes the entry that `dispatch_process_spawn` created.
    pub fn unbind_spawned_process(&mut self, pid: u32) {
        if self.state.processes.remove_child(pid).is_none() {
            self.log_invariant_break(
                "process.rollback_of_unknown_pid",
                format_args!(
                    "unbind_spawned_process({pid:#x}): no child entry to \
                     remove (boot pid or never minted)"
                ),
            );
        }
    }

    /// Reports the exit status for `pid`.
    /// Returns `None` until the host records an exit for `pid`.
    pub fn process_exit_status(&self, pid: u32) -> Option<i32> {
        self.state
            .processes
            .get(pid)
            .and_then(|entry| entry.exit_status)
    }
}
