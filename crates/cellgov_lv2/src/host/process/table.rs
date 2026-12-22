//! Tracks guest processes and their runtime unit bindings.

use cellgov_event::UnitId;
use cellgov_mem::lanes::{source, LaneEntryMut, LaneMap, LaneValue, ObjectLanes};

use cellgov_ps3_abi::lv2::process::{BOOT_PROCESS_PID, BOOT_PROCESS_PPID};

/// Per-process identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessEntry {
    /// Parent pid.
    pub ppid: u32,
    /// Program authority id from the SELF.
    /// For a raw ELF, this holds the retail application authority id.
    /// The kernel reports it through package 2 of `sys_ss_access_control_engine`.
    pub authority_id: u64,
    /// Capability word `ctrl_flags1` from the SELF header.
    /// If the header lacks the record, this field is zero.
    /// This word controls the root and debug predicates.
    pub control_flags1: u32,
    /// Exit status that remains available to `sys_process_get_status` after exit.
    pub exit_status: Option<i32>,
    /// Whether `_sys_prx_register_module` succeeded without an import bind request.
    /// After the first such success, later calls for a non-CoreOS process return `CELL_EAGAIN`.
    pub module_registered: bool,
}

impl LaneValue for ProcessEntry {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.ppid));
        lanes.lane(2, 0, self.authority_id);
        lanes.lane(3, 0, u64::from(self.control_flags1));
        lanes.lane(4, 0, u64::from(self.exit_status.is_some()));
        lanes.lane(
            5,
            0,
            self.exit_status
                .map_or(0, |status| u64::from(status as u32)),
        );
        lanes.lane(6, 0, u64::from(self.module_registered));
    }
}

/// Table of guest processes, keyed by pid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessTable {
    entries: LaneMap<u32, ProcessEntry>,
    /// An unbound unit belongs to the boot process.
    /// The runtime binds a child process's units after registration.
    unit_processes: LaneMap<UnitId, u32>,
}

impl ProcessTable {
    /// Table holding only the boot process with fallback identity.
    pub fn new_boot() -> Self {
        let mut entries = LaneMap::new(source::PROCESS, u64::from);
        entries.insert(
            BOOT_PROCESS_PID,
            ProcessEntry {
                ppid: BOOT_PROCESS_PPID,
                authority_id: cellgov_ps3_abi::format::sce::RETAIL_APP_PROGRAM_AUTHORITY_ID,
                control_flags1: 0,
                exit_status: None,
                module_registered: false,
            },
        );
        Self {
            entries,
            unit_processes: LaneMap::new(source::PROCESS_UNIT, UnitId::raw),
        }
    }

    /// Read the boot process entry.
    ///
    /// # Panics
    ///
    /// Panics if the table lacks the boot entry. [`Self::remove_child`] keeps that entry.
    pub fn boot(&self) -> &ProcessEntry {
        self.entries
            .get(BOOT_PROCESS_PID)
            .expect("boot process entry always present")
    }

    /// Borrows the boot entry through a guard that updates the table's partial.
    ///
    /// # Panics
    ///
    /// Panics if the table lacks the boot entry, as in [`Self::boot`].
    pub fn boot_mut(&mut self) -> LaneEntryMut<'_, u32, ProcessEntry> {
        self.entries
            .get_mut(BOOT_PROCESS_PID)
            .expect("boot process entry always present")
    }

    /// Read-only lookup by pid.
    pub fn get(&self, pid: u32) -> Option<&ProcessEntry> {
        self.entries.get(pid)
    }

    /// Inserts a child entry and returns `true` if the pid is free.
    /// If the pid is in use, returns `false` and preserves the existing entry.
    pub fn insert_child(&mut self, pid: u32, entry: ProcessEntry) -> bool {
        if self.entries.contains_key(pid) {
            return false;
        }
        self.entries.insert(pid, entry);
        true
    }

    /// Counts exited children until their entries leave the table.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The boot entry keeps this table nonempty.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Iterate `(pid, entry)` in pid order.
    pub fn iter(&self) -> impl Iterator<Item = (u32, &ProcessEntry)> {
        self.entries.iter()
    }

    /// Borrows an entry through a guard that updates the table's partial.
    pub fn get_mut(&mut self, pid: u32) -> Option<LaneEntryMut<'_, u32, ProcessEntry>> {
        self.entries.get_mut(pid)
    }

    /// Rolls back a failed spawn by removing the child entry and its unit bindings.
    /// The boot entry stays in the table.
    pub fn remove_child(&mut self, pid: u32) -> Option<ProcessEntry> {
        if pid == BOOT_PROCESS_PID {
            return None;
        }
        self.unit_processes.retain(|_, p| *p != pid);
        self.entries.remove(pid)
    }

    /// Selects a child pid by adding `0x100` to the highest pid, with saturation.
    /// The step is CellGov's own. The console's allocation pattern is unestablished.
    pub fn next_child_pid(&self) -> u32 {
        let max = self.entries.keys().next_back().unwrap_or(BOOT_PROCESS_PID);
        max.saturating_add(0x100)
    }

    /// Bind `unit` to `pid`; untracked units are the boot process.
    pub fn bind_unit(&mut self, unit: UnitId, pid: u32) {
        self.unit_processes.insert(unit, pid);
    }

    /// The pid `unit` belongs to.
    pub fn process_of_unit(&self, unit: UnitId) -> u32 {
        self.unit_processes
            .get(unit)
            .copied()
            .unwrap_or(BOOT_PROCESS_PID)
    }

    /// Units bound to `pid`, in unit-id order. Empty for the boot
    /// process (its units are never bound).
    pub fn units_of(&self, pid: u32) -> Vec<UnitId> {
        self.unit_processes
            .iter()
            .filter(|(_, p)| **p == pid)
            .map(|(u, _)| u)
            .collect()
    }

    /// Iterate `(unit, pid)` bindings in unit-id order.
    pub fn unit_bindings(&self) -> impl Iterator<Item = (UnitId, &u32)> {
        self.unit_processes.iter()
    }

    /// The table's partial of the sync-state sum: the process entries
    /// and the unit bindings.
    pub fn sync_partial(&self) -> u128 {
        self.entries
            .partial()
            .wrapping_add(self.unit_processes.partial())
    }

    /// [`Self::sync_partial`] computed from every entry.
    pub fn sync_partial_from_scratch(&self) -> u128 {
        self.entries
            .partial_from_scratch()
            .wrapping_add(self.unit_processes.partial_from_scratch())
    }
}

#[cfg(test)]
#[path = "tests/table_tests.rs"]
mod tests;
