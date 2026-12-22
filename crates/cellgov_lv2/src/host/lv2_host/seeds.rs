//! The boot-state seeds, the committed-effect witness and the pending region installs.

use std::collections::BTreeMap;

use crate::host::mmapper::SystemStateSeed;
use crate::host::system_ipc_witness::SystemIpcMapping;

use super::model::Lv2Host;

impl Lv2Host {
    /// Register or replace the boot-state seed for `shm_ipc_key`.
    /// Register the seed before the first map of the matching shared-memory segment.
    pub fn register_system_seed(&mut self, seed: SystemStateSeed) {
        self.derived
            .system_state_seeds
            .insert(seed.shm_ipc_key, seed);
    }

    /// Boot-registered seeds keyed by `shm_ipc_key`.
    pub fn system_state_seeds(&self) -> &BTreeMap<u64, SystemStateSeed> {
        &self.derived.system_state_seeds
    }

    /// Reports whether `sys_mmapper_map_shared_memory` or `sys_mmapper_search_and_map`
    /// applied the seed for `shm_ipc_key`.
    pub fn system_seed_applied(&self, shm_ipc_key: u64) -> bool {
        self.derived.system_seeds_applied.contains(&shm_ipc_key)
    }

    /// Mapped guest base of the seeded shm, once applied.
    pub fn system_seed_base(&self, shm_ipc_key: u64) -> Option<u32> {
        self.derived.system_seed_bases.get(&shm_ipc_key).copied()
    }

    /// Count of event queues registered under an ipc key.
    pub fn keyed_event_queue_count(&self) -> usize {
        self.derived.event_queue_ipc.len()
    }

    /// Count committed writes to namespace-keyed shared memory that process `pid` maps.
    ///
    /// # Cross-module contract
    ///
    /// After a successful commit, call this once with the applied effects and the process ID of the unit.
    /// Time is proportional to the number of writes times the number of mappings.
    /// If there are no namespace mappings, this returns immediately.
    pub fn note_committed_effects(&mut self, pid: u32, effects: &[cellgov_effects::Effect]) {
        if self.obs.system_ipc_mappings.is_empty() {
            return;
        }
        for effect in effects {
            let cellgov_effects::Effect::SharedWriteIntent { range, .. } = effect else {
                continue;
            };
            let start = range.start().raw();
            let end = start.saturating_add(range.length());
            let hit = self
                .obs
                .system_ipc_mappings
                .range((pid, 0)..=(pid, u32::MAX))
                .map(|(_, m)| m)
                .find(|m| {
                    let m_start = u64::from(m.base);
                    start < m_start + u64::from(m.size) && m_start < end
                })
                .map(|m| m.ipc_key);
            if let Some(ipc_key) = hit {
                self.obs.system_ipc_witness.shm_writes += 1;
                self.obs.system_ipc_witness.note_key(ipc_key);
            }
        }
    }

    /// Records a mapping only if its memory ID has a system IPC key.
    pub(in crate::host) fn note_system_ipc_map(
        &mut self,
        pid: u32,
        mem_id: u32,
        base: u32,
        size: u32,
    ) {
        let Some((ipc_key, _)) = self.state.mmapper_ipc.iter().find(|&(_, &id)| id == mem_id)
        else {
            return;
        };
        if !crate::host::is_system_ipc_key(ipc_key) {
            return;
        }
        self.obs.system_ipc_mappings.insert(
            (pid, base),
            SystemIpcMapping {
                ipc_key,
                base,
                size,
            },
        );
        self.obs.system_ipc_witness.shm_maps += 1;
        self.obs.system_ipc_witness.note_key(ipc_key);
    }

    /// Read-only view for dispatch tests. The runtime drains the pending installs.
    #[cfg(all(test, debug_assertions))]
    pub(in crate::host) fn drain_pending_region_installs_inspect(
        &self,
    ) -> &[crate::host::mmapper::PendingRegionInstall] {
        &self.derived.pending_region_installs
    }
}
