//! Diagnostics that the LV2 host collects without changing guest state.

use std::collections::{BTreeMap, BTreeSet};

use cellgov_diag::Gap;
use cellgov_time::GuestTicks;

use super::system_ipc_witness::{SystemIpcMapping, SystemIpcWitness};

/// Per-ordinal evidence collected when the null backend refuses a syscall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnsupportedSyscallWitness {
    /// Times this ordinal reached the null backend.
    pub hits: u64,
    /// Guest tick of the first such call.
    pub first_hit: GuestTicks,
}

/// Counters, logs, and names for diagnosing LV2 execution.
#[derive(Debug, Clone, Default)]
pub struct Lv2Observability {
    /// Ring waits on `cond[1]` that complete immediately.
    pub cond_ring_wakes: u64,
    /// Parks on cellSysutil `cond[0]` while the caller waits for producer completion, counted per slot.
    pub cond0_producer_waits_by_slot: BTreeMap<u64, u64>,
    /// Dispatches of `sys_cond_signal`.
    pub cond_signal_dispatches: u64,
    /// `_sys_prx_unload_module` calls refused for resident firmware modules.
    pub prx_unload_rejections: u64,
    /// Dispatches of `sys_cond_signal` per IPC key at condition-variable creation.
    pub cond_keyed_signal_counts: BTreeMap<u64, u64>,
    /// Counts attempts and successful binds for `sys_event_port_connect_ipc` across all namespaces.
    pub event_port_ipc_connects: (u64, u64),
    /// Service events that `sys_config` drops when the queue is full or destroyed.
    pub config_events_dropped: u64,
    /// PS3AV command counts by ID on the virtual UART.
    pub uart_cids: BTreeMap<u32, u64>,
    /// PS3AV commands with unknown IDs, counted per ID.
    pub uart_unknown_cids: BTreeMap<u32, u64>,
    /// Bytes of replies and events that did not fit in the UART receive ring.
    pub uart_rx_overflow_bytes: u64,
    /// HDMI events whose enable bit was clear when they fired.
    pub uart_events_gated: u64,
    /// Blocking calls to `sys_uart_receive` that arrive while another reader remains parked.
    pub uart_readers_queued: u64,
    /// Live-handle `sys_usbd` calls that failed because the device or pipe was absent.
    pub usbd_no_device_refusals: u64,
    /// UTF-8 guest paths for which syscall 480 or 497 returned `CELL_ENOENT`, with counts.
    pub prx_load_misses: BTreeMap<String, u64>,
    /// Null-backend refusals by syscall number.
    pub unsupported_syscalls: BTreeMap<u64, UnsupportedSyscallWitness>,
    /// Operations on the firmware system IPC namespace.
    pub system_ipc_witness: SystemIpcWitness,
    /// Shared-memory mappings by process and base. The host uses these to count writes to namespace segments.
    /// A remap at the same address replaces the previous entry for that process.
    pub(in crate::host) system_ipc_mappings: BTreeMap<(u32, u32), SystemIpcMapping>,
    /// Running count of host-invariant breaks.
    pub invariant_break_count: usize,
    /// Break counts by the site string that `log_invariant_break` receives.
    pub invariant_break_sites: BTreeMap<&'static str, u64>,
    /// First invariant break, formatted as `site: details` for [`Self::first_invariant_break_line`].
    pub first_invariant_break: Option<String>,
    /// The invariant breaks that the runtime did not take yet.
    ///
    /// The runtime drains these entries after dispatch. [`super::Lv2Host::clear_observability`] preserves entries that arrive after the drain.
    pub(in crate::host) pending_invariant_breaks: Vec<super::diagnostics::InvariantBreak>,
    /// The part that would give a result that the running dispatch assumes.
    /// See [`super::Lv2Host::assume`].
    pub(in crate::host) assumed: Option<Gap>,
    /// Captured `sys_tty_write` byte stream.
    pub tty_log: Vec<u8>,
    /// Calls to `dispatch_thread_initialize`.
    pub spu_thread_initialize_dispatches: u64,
    /// Calls to `cond_reacquire_wake`, counted at entry.
    pub cond_reacquire_wake_calls: u64,
    /// Guest library names by unresolved import NID. The boot GOT patcher supplies these names.
    pub unresolved_import_requesters: BTreeMap<u32, BTreeSet<String>>,
    /// Syscall 484 calls that pass option validation or return `CELL_EAGAIN` for repeat registration.
    pub prx_register_module_count: u64,
    /// Valid syscall 484 calls that took the CoreOS manual-link branch.
    pub prx_register_module_manual_count: u64,
    /// GOT slots bound by the CoreOS manual-link branch.
    pub prx_register_module_linked: u64,
    /// Unresolved import NIDs in the manual-link branch.
    pub prx_register_module_unresolved: u64,
    /// Boot-wide count of `sys_lwmutex_lock` calls that returned `CELL_ESRCH` for an unknown ID.
    /// A system-class program authority ID raises it: libsysmodule then creates no load lock.
    pub lwmutex_unknown_lock_count: u64,
    /// Counts nonzero codes from immediate dispatch, including successful IDs.
    ///
    /// See [`Self::wait_timeout_expiries`] for timeout counts on wake.
    pub dispatch_nonzero_returns: BTreeMap<u64, u64>,
    /// Nonzero immediate returns grouped by request arm and code.
    pub dispatch_return_pairs: BTreeMap<(&'static str, u64), u64>,
    /// Parks by wait arm and timeout in microseconds. Zero means an indefinite wait.
    pub park_timeouts: BTreeMap<(&'static str, u64), u64>,
    /// Waits whose timers expire and remove their waiter, grouped by primitive.
    /// For a condition wait, the host counts the expiry before it tries to reacquire the mutex.
    pub wait_timeout_expiries: BTreeMap<&'static str, u64>,
    /// Waiters removed on process exit, grouped by primitive.
    pub process_exit_waiter_purges: BTreeMap<&'static str, u64>,
    /// Mutexes whose owners exit and keep ownership, which blocks other threads from acquiring them.
    pub process_exit_retained_mutex_owners: u64,
    /// Kernel IDs that remain live after process exit because another process can reach the object.
    pub process_exit_retained_ids: u64,
    /// `sys_mutex_unlock` calls refused with `CELL_EPERM` because the caller did not own the mutex.
    pub mutex_unlock_not_owner_count: u64,
    /// Syscall 480 or 497 registry misses that create a firmware stub with a live kernel ID.
    pub prx_load_hle_stub_count: u64,
    /// Syscall 480 or 497 calls that return `CELL_ENOENT`, including calls with non-UTF-8 paths.
    pub prx_load_not_found_count: u64,
}

impl Lv2Observability {
    /// Reports the first break and total count since the last [`super::Lv2Host::clear_observability`].
    /// If the interval contains no breaks, the method returns `None`.
    pub fn first_invariant_break_line(&self) -> Option<String> {
        let first = self.first_invariant_break.as_ref()?;
        Some(format!(
            "lv2 host invariant break at {first} (the first of {})",
            self.invariant_break_count
        ))
    }

    /// Count producer-wait parks on `cond[0]` across all slots.
    pub fn cond0_producer_waits(&self) -> u64 {
        self.cond0_producer_waits_by_slot.values().sum()
    }

    /// Returns counts in this order.
    ///
    /// 1. [`Self::prx_register_module_count`].
    /// 2. Calls on the CoreOS manual-link branch.
    /// 3. GOT slots bound on that branch.
    /// 4. Unresolved import NIDs on that branch.
    pub fn prx_register_module_witness(&self) -> (u64, u64, u64, u64) {
        (
            self.prx_register_module_count,
            self.prx_register_module_manual_count,
            self.prx_register_module_linked,
            self.prx_register_module_unresolved,
        )
    }
}

#[cfg(test)]
#[path = "tests/observability_tests.rs"]
mod tests;
