//! Guest-visible LV2 state that the sync-state hash tracks through other state.

use std::collections::{BTreeMap, BTreeSet};

use crate::fs_store::FsMountTable;

use super::mmapper::{PendingRegionInstall, PendingRegionRemoval, SystemStateSeed};

/// Holds guest-visible state outside the host's sync partial.
///
/// Each field names the state that accounts for its exclusion.
/// A field with no such state belongs in [`super::state::Lv2State`].
#[derive(Debug, Clone)]
pub(in crate::host) struct Lv2Derived {
    /// Initial address of the user allocator. The hash includes its cursor and live blocks.
    pub(in crate::host) mem_alloc_base: u32,
    /// Boot seeds by IPC key. The first map of the matching segment writes the seed
    /// to hashed guest memory.
    pub(in crate::host) system_state_seeds: BTreeMap<u64, SystemStateSeed>,
    /// IPC keys whose seeds already wrote to guest memory. A later map skips the seed.
    pub(in crate::host) system_seeds_applied: BTreeSet<u64>,
    /// Guest bases for the condition wait's ring check, indexed by seed key.
    /// The bases come from hashed map effects.
    pub(in crate::host) system_seed_bases: BTreeMap<u64, u32>,
    /// Nonzero IPC keys of process-shared condition variables, copied from hashed guest memory.
    pub(in crate::host) cond_ipc_keys: BTreeMap<u32, u64>,
    /// Nonzero IPC keys of event queues. A port records the resolved binding in hashed state.
    pub(in crate::host) event_queue_ipc_keys: BTreeMap<u32, u64>,
    /// Event queue IDs by IPC key. The hashed port table records each resolved binding.
    pub(in crate::host) event_queue_ipc: BTreeMap<u64, u32>,
    /// Shared-memory installs. The runtime applies them to hashed guest memory
    /// before it commits the effects.
    pub(in crate::host) pending_region_installs: Vec<PendingRegionInstall>,
    /// Unmap requests that the runtime applies to hashed guest memory after dispatch.
    pub(in crate::host) pending_region_removals: Vec<PendingRegionRemoval>,
    /// One-MiB page areas as `(base, size)`. The runtime installs them in the caller's hashed address space.
    pub(in crate::host) pending_area_installs: Vec<(u64, usize)>,
    /// Base of the RSX context window awaiting installation in the caller's hashed address space.
    pub(in crate::host) pending_window_install: Option<u32>,
    /// Windows awaiting removal from the exited child's hashed address space.
    pub(in crate::host) released_process_windows: Vec<PendingRegionRemoval>,
    /// Immutable boot mounts. The dispatcher consults them if the file store has no path entry.
    pub(in crate::host) fs_mounts: FsMountTable,
    /// Version value from the boot ELF's `sys_proc_param` record, or `0xFFFFFFFF` if absent.
    /// The sync-state hash covers the title image in guest memory.
    ///
    /// Facts: `format.elf.process_param_segment`, `format.elf.process_param_prefix`.
    pub(in crate::host) sdk_version: u32,
    /// `TITLE_ID` from PARAM.SFO, padded with zeros. If no string is available, every byte is zero.
    /// Each query writes the value to hashed guest memory.
    pub(in crate::host) title_id: [u8; cellgov_ps3_abi::lv2::process::paramsfo::TITLE_ID_LEN],
    /// OPD addresses by firmware library and NID for syscall 484. An empty table leaves every import unresolved.
    /// The hash covers the firmware identity and the resulting GOT writes.
    pub(in crate::host) firmware_exports: BTreeMap<String, BTreeMap<u32, u32>>,
}
