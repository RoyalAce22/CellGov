//! Counts shared-memory, condition-variable, and event-queue activity under the firmware system-IPC key prefix.
//!
//! Facts: `lv2.ipc.system_event_queue_key`.

use std::collections::BTreeMap;

use cellgov_ps3_abi::lv2::ipc::{SYSTEM_IPC_KEY_NAMESPACE, SYSTEM_IPC_KEY_NAMESPACE_MASK};

/// Tests whether `ipc_key` has the firmware system-IPC prefix.
#[inline]
pub fn is_system_ipc_key(ipc_key: u64) -> bool {
    ipc_key & SYSTEM_IPC_KEY_NAMESPACE_MASK == SYSTEM_IPC_KEY_NAMESPACE
}

/// One mapped range of a namespace-keyed shm, recorded at 334 / 337.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SystemIpcMapping {
    pub(super) ipc_key: u64,
    pub(super) base: u32,
    pub(super) size: u32,
}

/// Per-event counters for the system-IPC namespace, split by channel.
///
/// These counters do not participate in dispatch decisions or the sync-state hash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemIpcWitness {
    /// Syscall 332 calls that allocate a fresh memory ID for a namespace key.
    pub shm_creates: u64,
    /// Syscall 332 calls that reuse a memory ID for a namespace key.
    pub shm_attaches: u64,
    /// Maps (334 / 337) of a namespace-keyed shm into guest memory.
    pub shm_maps: u64,
    /// Committed `SharedWriteIntent` ranges intersecting a recorded
    /// namespace shm mapping.
    ///
    /// The count excludes:
    ///
    /// - Writes through aliases outside syscalls 334 and 337.
    /// - Conditional stores.
    /// - SPU DMA.
    pub shm_writes: u64,
    /// `sys_cond_create` (105) calls carrying a namespace ipc_key.
    pub cond_creates: u64,
    /// Calls to `sys_cond_wait` on a namespace-keyed condition variable.
    /// The count includes waits that return immediately.
    pub cond_waits: u64,
    /// Signal calls on namespace-keyed condition variables.
    /// The count includes calls with no waiter.
    pub cond_signals: u64,
    /// `sys_event_queue_create` (128) calls carrying a namespace
    /// ipc_key not yet registered.
    pub event_queue_creates: u64,
    /// Queue creation calls refused with `CELL_EEXIST` for a registered namespace key.
    pub event_queue_references: u64,
    /// `sys_event_port_send` (138) deliveries to a namespace-keyed
    /// queue.
    pub event_queue_enqueues: u64,
    /// `sys_event_port_connect_ipc` (140) calls naming a namespace
    /// key, counted before the resolve so a miss is visible too.
    pub event_port_connects: u64,
    /// Event totals by namespace key. The count includes only events that name one key.
    pub keys_touched: BTreeMap<u64, u64>,
}

impl SystemIpcWitness {
    /// `true` when no namespace event of any kind was observed.
    pub fn is_silent(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn note_key(&mut self, ipc_key: u64) {
        *self.keys_touched.entry(ipc_key).or_insert(0) += 1;
    }
}

#[cfg(test)]
#[path = "tests/system_ipc_witness_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/system_ipc_process_tests.rs"]
mod process_tests;
