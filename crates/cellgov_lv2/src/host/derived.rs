//! [`Lv2Derived`]: the unhashed-but-guest-visible partition of
//! [`super::Lv2Host`].
//!
//! The bucket invariant is not "not hashed" -- it is "unhashed
//! because a divergence here is caught elsewhere." Every field's doc
//! names where. A field with no such answer belongs in
//! [`super::state::Lv2State`].

use std::collections::{BTreeMap, BTreeSet};

use crate::fs_store::FsMountTable;

use super::mmapper::{PendingRegionInstall, PendingRegionRemoval, SystemStateSeed};

/// Guest-visible state excluded from the host's sync partial, each field
/// with the reason a divergence in it is caught elsewhere.
#[derive(Debug, Clone)]
pub(in crate::host) struct Lv2Derived {
    /// The low end of the user region `sys_memory_allocate` places
    /// blocks in, where `mem_alloc_ptr` started this boot. Boot config;
    /// `mem_alloc_ptr` and the live blocks already carry the allocator
    /// into the hash.
    pub(in crate::host) mem_alloc_base: u32,
    /// Boot-registered seeds keyed by `shm_ipc_key`; immutable after
    /// boot. Applied at most once, on the first 334 / 337 map of the
    /// matching shm. The seed writes settle via `GuestMemory` (hashed
    /// there).
    pub(in crate::host) system_state_seeds: BTreeMap<u64, SystemStateSeed>,
    /// Keys whose seed has been applied; suppresses re-application on
    /// a re-map. Derived from the seed map and the hashed seed
    /// writes, which settle via `GuestMemory`.
    pub(in crate::host) system_seeds_applied: BTreeSet<u64>,
    /// `shm_ipc_key -> mapped guest base` recorded when a seed is
    /// applied. The cond ring-check wake reads slot state through
    /// this base. Derived from the hashed map effects.
    pub(in crate::host) system_seed_bases: BTreeMap<u64, u32>,
    /// `cond id -> create-time ipc_key` for process-shared conds
    /// (key 0 entries are not stored). Create-time config mirrored
    /// from guest memory (hashed there).
    pub(in crate::host) cond_ipc_keys: BTreeMap<u32, u64>,
    /// `event-queue id -> create-time ipc_key` for keyed queues (key 0
    /// entries are not stored), mirroring [`Self::cond_ipc_keys`].
    /// Create-time config; a divergent binding surfaces in the hashed
    /// port table when a connect resolves through it.
    pub(in crate::host) event_queue_ipc_keys: BTreeMap<u32, u64>,
    /// `ipc_key -> queue id` for keyed event queues, in creation
    /// order. A divergent entry surfaces in the hashed port table
    /// when `sys_event_port_connect_ipc` resolves through it.
    pub(in crate::host) event_queue_ipc: BTreeMap<u64, u32>,
    /// Pending region-install requests emitted by 334 / 337. Drained
    /// by the runtime post-dispatch and applied to `GuestMemory`
    /// (hashed there) before the dispatch's effects commit.
    pub(in crate::host) pending_region_installs: Vec<PendingRegionInstall>,
    /// The region-removal requests 335 emits. The runtime drains them
    /// after dispatch and applies them to `GuestMemory` (hashed there),
    /// as it does [`Self::pending_region_installs`].
    pub(in crate::host) pending_region_removals: Vec<PendingRegionRemoval>,
    /// The 1 MiB-page areas `sys_memory_allocate` took, as
    /// `(base, size)`. The runtime drains them after dispatch and
    /// installs each in the caller's space (hashed there).
    pub(in crate::host) pending_area_installs: Vec<(u64, usize)>,
    /// The base of the RSX context window `sys_rsx_context_allocate`
    /// opened, until the runtime takes it after dispatch and maps the
    /// window in the caller's space (hashed there).
    pub(in crate::host) pending_window_install: Option<u32>,
    /// The windows an exited child held, which the runtime takes out of
    /// that child's space as it does a 335's (hashed there).
    pub(in crate::host) released_process_windows: Vec<PendingRegionRemoval>,
    /// Consulted by the dispatch layer when a guest path is not
    /// pre-registered in the fs store. Boot populates from the
    /// title manifest; immutable thereafter.
    pub(in crate::host) fs_mounts: FsMountTable,
    /// `sys_process_get_sdk_version` return value, read at boot from
    /// the title ELF's `sys_proc_param` record.
    ///
    /// `cellgov_ppu::loader::find_sys_process_param` locates that
    /// record by its magic word. The program header that declares it
    /// is `PT_LOOS + 1`, in the ELF gABI's OS-specific range. The
    /// record opens `size`, `magic`, `version`, `sdk_version`, so its
    /// fourth word is what this syscall reports. `0xFFFFFFFF` is the
    /// record's own unknown-version sentinel, the value a title with
    /// no param segment shows, and it is the default here.
    ///
    /// Boot-time constant read from the title image, whose bytes are
    /// hashed in `GuestMemory`.
    pub(in crate::host) sdk_version: u32,
    /// The title id field of the `_sys_process_get_paramsfo` record:
    /// the `TITLE_ID` of the booted title's PARAM.SFO, zero-padded.
    /// All zero for a boot with no PARAM.SFO, or with one that gives no
    /// `TITLE_ID` string.
    ///
    /// Boot-time constant. Each query writes it into `GuestMemory`
    /// (hashed there).
    pub(in crate::host) title_id: [u8; cellgov_ps3_abi::lv2::process::paramsfo::TITLE_ID_LEN],
    /// Firmware library name -> NID -> OPD address, supplied at boot
    /// from the loaded firmware set. The sc 484 CoreOS branch resolves
    /// a caller's import NIDs against it under the library each import
    /// entry names; empty for a boot with no firmware set, which makes
    /// every import unresolved rather than wrong. Immutable
    /// boot-derived data: the firmware identity it derives from enters
    /// the sync partial, and the GOT writes it steers settle via
    /// `GuestMemory`.
    pub(in crate::host) firmware_exports: BTreeMap<String, BTreeMap<u32, u32>>,
}
