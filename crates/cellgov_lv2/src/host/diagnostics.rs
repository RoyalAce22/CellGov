//! Reports host invariant breaks to the runtime for tracing.

use cellgov_diag::{CallNumber, Gap};
use cellgov_effects::Effect;
use cellgov_event::UnitId;

use crate::dispatch::{Lv2Dispatch, PendingResponse};
use crate::ppu_thread::PpuThreadId;

use super::Lv2Host;

/// Category of a host-side invariant break.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InvariantBreakReason {
    /// A break with no specific category.
    Unspecified,
}

/// One host-side invariant break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvariantBreak {
    /// The category.
    pub reason: InvariantBreakReason,
    /// The name of the place in the host.
    pub site: &'static str,
    /// The call that is the subject of `details`. The text does not name it.
    pub call: Option<CallNumber>,
    /// What broke. It can hold text of the guest.
    pub details: String,
    /// Whether it is the first break at `site`.
    pub first_at_site: bool,
    /// Whether the log already has it. The runtime then puts it in the trace
    /// alone.
    pub is_reported: bool,
}

/// The first invariant break since the last
/// [`Lv2Host::clear_observability`], and the number of breaks since then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FirstInvariantBreak {
    /// The first break, as it was when the host recorded it.
    pub broken: InvariantBreak,
    /// The number of breaks, which includes the first one.
    pub count: usize,
}

impl Lv2Host {
    /// Drains pending invariant breaks.
    pub fn drain_pending_invariant_breaks(&mut self) -> std::vec::Drain<'_, InvariantBreak> {
        self.obs.pending_invariant_breaks.drain(..)
    }

    /// Drain shared-memory region installs from syscalls 334 and 337.
    ///
    /// For each request, call `GuestMemory::install_region` before the dispatch effects commit.
    /// Use [`Self::take_segment_contents`] to restore the segment.
    /// If an IPC key is present, the runtime keeps its shared views coherent.
    pub fn drain_pending_region_installs(
        &mut self,
    ) -> impl Iterator<Item = (u64, usize, Option<u64>, u32)> + '_ {
        self.derived
            .pending_region_installs
            .drain(..)
            .map(|p| (p.addr, p.size, p.ipc_key, p.mem_id))
    }

    /// Drains areas with 1 MiB pages as `(base, size)`.
    ///
    /// Install each area in the caller's address space before the dispatch effects commit.
    pub fn drain_pending_area_installs(&mut self) -> impl Iterator<Item = (u64, usize)> + '_ {
        self.derived.pending_area_installs.drain(..)
    }

    /// Take a newly opened RSX context window's base, if present.
    ///
    /// Before the dispatch effects commit, map these blocks in the caller's address space:
    ///
    /// - Control block.
    /// - Driver-info block.
    /// - Report block.
    pub fn take_pending_window_install(&mut self) -> Option<u32> {
        self.derived.pending_window_install.take()
    }

    /// Drain shared-memory removals from syscall 335.
    ///
    /// If a memory ID is present, use [`Self::park_segment_contents`] to save the window bytes.
    /// Remove the region from the caller's address space.
    /// If an IPC key is present, unregister the shared view.
    pub fn drain_pending_region_removals(
        &mut self,
    ) -> impl Iterator<Item = (u64, usize, Option<u64>, Option<u32>)> + '_ {
        self.derived
            .pending_region_removals
            .drain(..)
            .map(|p| (p.addr, p.size, p.ipc_key, Some(p.mem_id)))
    }

    /// Drain the exited child's windows after [`Self::mark_process_exited`].
    ///
    /// Remove the windows from the child's address space.
    /// If the exit freed the segment, the memory ID is `None`.
    pub fn drain_released_process_windows(
        &mut self,
    ) -> impl Iterator<Item = (u64, usize, Option<u64>, Option<u32>)> + '_ {
        let handles = &self.state.mmapper_handles;
        self.derived.released_process_windows.drain(..).map(|p| {
            let kept = handles.get(p.mem_id).is_some().then_some(p.mem_id);
            (p.addr, p.size, p.ipc_key, kept)
        })
    }

    /// Use a memory ID that still names a live segment.
    /// This saves the bytes for the segment's next map.
    pub fn park_segment_contents(&mut self, mem_id: u32, bytes: Vec<u8>) {
        if !self.state.mmapper_handles.park(mem_id, bytes) {
            self.log_invariant_break(
                "dispatch.mmapper_park_unknown_mem_id",
                format_args!("unmapped window of mem_id {mem_id:#x}, which no handle names"),
            );
        }
    }

    /// The contents an unmap parked for `mem_id`, taken back for a new
    /// window; `None` for a segment never unmapped.
    pub fn take_segment_contents(&mut self, mem_id: u32) -> Option<Vec<u8>> {
        self.state.mmapper_handles.take_parked(mem_id)
    }

    /// Records an invariant break in builds with debug assertions disabled.
    ///
    /// # Panics
    ///
    /// Panics when debug assertions are enabled.
    pub(super) fn record_invariant_break(
        &mut self,
        site: &'static str,
        details: std::fmt::Arguments<'_>,
    ) {
        debug_assert!(false, "lv2 host invariant break at {site}: {details}");
        self.log_invariant_break(site, details);
    }

    /// Record an invariant break on a path reachable by ordinary guest input.
    ///
    /// Every break updates the counts.
    pub fn log_invariant_break(&mut self, site: &'static str, details: std::fmt::Arguments<'_>) {
        self.log_break(site, None, details);
    }

    /// [`Self::log_invariant_break`] for a break whose subject is `call`.
    ///
    /// `details` continues a sentence that starts with the name of the call.
    /// The log adds that name.
    pub fn log_call_break(
        &mut self,
        site: &'static str,
        call: CallNumber,
        details: std::fmt::Arguments<'_>,
    ) {
        self.log_break(site, Some(call), details);
    }

    fn log_break(
        &mut self,
        site: &'static str,
        call: Option<CallNumber>,
        details: std::fmt::Arguments<'_>,
    ) {
        self.obs.invariant_break_count = self.obs.invariant_break_count.saturating_add(1);
        let slot = self.obs.invariant_break_sites.entry(site).or_insert(0);
        *slot = slot.saturating_add(1);
        let broken = InvariantBreak {
            reason: InvariantBreakReason::Unspecified,
            site,
            call,
            details: details.to_string(),
            first_at_site: *slot == 1,
            is_reported: false,
        };
        if self.obs.first_invariant_break.is_none() {
            self.obs.first_invariant_break = Some(broken.clone());
        }
        self.obs.pending_invariant_breaks.push(broken);
    }

    /// Marks each invariant break that the runtime did not take yet as reported.
    pub fn mark_pending_invariant_breaks_reported(&mut self) {
        for broken in &mut self.obs.pending_invariant_breaks {
            broken.is_reported = true;
        }
    }

    /// The invariant breaks that the runtime did not take yet.
    pub fn pending_invariant_breaks(&self) -> &[InvariantBreak] {
        &self.obs.pending_invariant_breaks
    }

    /// Makes the running dispatch a stub, because it assumes a result that the
    /// part `gap` would give.
    ///
    /// A route arm states the outcome of its whole call. A handler calls this
    /// for a result that it assumes on one path only.
    pub(super) fn assume(&mut self, gap: Gap) {
        self.obs.assumed.get_or_insert(gap);
    }

    /// Break count for one site.
    pub fn invariant_break_site_count(&self, site: &str) -> u64 {
        self.obs
            .invariant_break_sites
            .get(site)
            .copied()
            .unwrap_or(0)
    }

    /// Resolve the unit to wake for `thread`.
    ///
    /// If this returns `None`, skip the wake. The host records the missing unit as an invariant break.
    ///
    /// # Panics
    ///
    /// Panics if the thread has no running unit and debug assertions are enabled.
    pub(super) fn resolve_wake_thread(
        &mut self,
        thread: PpuThreadId,
        site: &'static str,
    ) -> Option<UnitId> {
        match self.state.ppu_threads.running_unit(thread) {
            Some(unit) => Some(unit),
            None => {
                self.record_invariant_break(
                    site,
                    format_args!(
                        "PpuThreadId {thread:?} dequeued from a primitive waiter list but \
                         not in PpuThreadTable; wake skipped"
                    ),
                );
                None
            }
        }
    }

    /// Resolve the unit of each waiter in `waiters`, in order, keeping
    /// what rides with it. A waiter [`Self::resolve_wake_thread`] cannot
    /// resolve under `site` drops out.
    pub(super) fn collect_wakes<T>(
        &mut self,
        site: &'static str,
        waiters: impl IntoIterator<Item = (PpuThreadId, T)>,
    ) -> Vec<(UnitId, T)> {
        let mut woken = Vec::new();
        for (thread, rides) in waiters {
            if let Some(unit) = self.resolve_wake_thread(thread, site) {
                woken.push((unit, rides));
            }
        }
        woken
    }
}

/// A code-0 return that wakes each unit in `woken`, in order, with its
/// pending response if it has one.
pub(super) fn wake_and_return(
    woken: Vec<(UnitId, Option<PendingResponse>)>,
    effects: Vec<Effect>,
) -> Lv2Dispatch {
    let woken_unit_ids = woken.iter().map(|&(unit, _)| unit).collect();
    let response_updates = woken
        .into_iter()
        .filter_map(|(unit, pending)| pending.map(|pending| (unit, pending)))
        .collect();
    Lv2Dispatch::WakeAndReturn {
        code: 0,
        woken_unit_ids,
        response_updates,
        effects,
    }
}

/// [`wake_and_return`], or a code-0 return with `effects` alone when
/// `woken` is empty.
pub(super) fn wake_or_ok(
    woken: Vec<(UnitId, Option<PendingResponse>)>,
    effects: Vec<Effect>,
) -> Lv2Dispatch {
    if woken.is_empty() {
        return Lv2Dispatch::Immediate { code: 0, effects };
    }
    wake_and_return(woken, effects)
}

#[cfg(test)]
#[path = "tests/first_invariant_break_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/alias_wake_tests.rs"]
mod alias_wake_tests;
