//! The lwmutex hold counts and the fs-fd and lwcond object counters.

use cellgov_event::UnitId;

use crate::ppu_thread::PpuThreadId;

use super::model::Lv2Host;

impl Lv2Host {
    /// Distinct lwmutexes currently held by `tid`.
    pub fn lwmutex_holds_for(&self, tid: PpuThreadId) -> u32 {
        self.state.lwmutex_holds.get(tid).copied().unwrap_or(0)
    }

    /// Increments the count of distinct lwmutexes that the thread holds.
    ///
    /// Count an acquisition from the free state or a transfer from another owner.
    /// The user-space lock record holds the separate recursion count.
    ///
    /// # Panics
    ///
    /// Panics if the count is `u32::MAX` and debug assertions are enabled.
    pub fn lwmutex_holds_inc(&mut self, tid: PpuThreadId) {
        let count = self.lwmutex_holds_for(tid);
        debug_assert!(count < u32::MAX, "lwmutex hold count overflow on {tid:?}",);
        self.state
            .lwmutex_holds
            .insert(tid, count.saturating_add(1));
    }

    /// Decrements the hold count. In release builds the count saturates at zero.
    ///
    /// # Panics
    ///
    /// Panics if `tid` has no positive count and debug assertions are enabled.
    pub fn lwmutex_holds_dec(&mut self, tid: PpuThreadId) {
        if let Some(&count) = self.state.lwmutex_holds.get(tid) {
            debug_assert!(count > 0, "lwmutex hold count underflow on {tid:?}",);
            match count.saturating_sub(1) {
                0 => {
                    self.state.lwmutex_holds.remove(tid);
                }
                left => {
                    self.state.lwmutex_holds.insert(tid, left);
                }
            }
        } else {
            debug_assert!(
                false,
                "lwmutex_holds_dec on {tid:?} with no entry; inc/dec pairing leaked",
            );
        }
    }

    /// Used at thread-exit and stale-owner recovery so a dead
    /// thread's count does not leak.
    pub fn lwmutex_holds_clear(&mut self, tid: PpuThreadId) {
        self.state.lwmutex_holds.remove(tid);
    }

    /// `false` when `unit` has no PPU thread mapping.
    pub fn unit_holds_lwmutex(&self, unit: UnitId) -> bool {
        match self.state.ppu_threads.thread_id_for_unit(unit) {
            Some(tid) => self.lwmutex_holds_for(tid) > 0,
            None => false,
        }
    }

    /// See [`ProcessCounts::fs_fd_inc`](crate::host::process::ProcessCounts::fs_fd_inc) for why
    /// closing a descriptor leaves this count unchanged.
    pub(in crate::host) fn fs_fd_count_inc(&mut self) {
        self.state.process_counts.fs_fd_inc();
    }

    /// Increment the live `sys_lwcond` object count.
    pub fn lwcond_count_inc(&mut self) {
        self.state.process_counts.lwcond_inc();
    }

    /// Decrement the live `sys_lwcond` count; saturates at 0.
    pub fn lwcond_count_dec(&mut self) {
        self.state.process_counts.lwcond_dec();
    }
}
