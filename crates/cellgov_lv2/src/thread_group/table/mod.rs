//! Stores managed SPU thread groups and their registrations.

mod hash;
mod lifecycle;
mod queues;
mod run_control;
mod signal;
mod threads;

#[cfg(doc)]
use super::NotifySpuFinishedError;
use super::ThreadGroup;
use cellgov_event::UnitId;
use cellgov_mem::lanes::{source, LaneMap};
use cellgov_ps3_abi::lv2::process::BOOT_PROCESS_PID;
#[cfg(doc)]
use cellgov_ps3_abi::lv2::spu::pool;

/// Table of managed SPU thread groups.
///
/// A registered unit belongs to exactly one of `unit_to_group` and `finished_units`.
/// `notify_spu_finished` moves it to `finished_units`. A second notification
/// returns [`NotifySpuFinishedError::AlreadyFinished`] while that entry remains.
#[derive(Debug, Clone)]
pub struct ThreadGroupTable {
    groups: LaneMap<u32, ThreadGroup>,
    unit_to_group: LaneMap<UnitId, u32>,
    finished_units: LaneMap<UnitId, u32>,
    /// Maps the synthetic ID `group_id * 256 + slot` to the raw `UnitId`.
    thread_id_to_unit: LaneMap<u32, u64>,
    next_id: u32,
    /// Stores the Raw SPU reservation that CellGov tracks per process.
    /// The model budgets the rest of [`pool::USABLE_SPUS`] for that process's managed threads.
    /// A missing entry means zero reserved SPUs.
    raw_limits: LaneMap<u32, u32>,
}

/// Uses hash object 0 for the boot process and the PID for every other process.
fn split_object(pid: u32) -> u64 {
    if pid == BOOT_PROCESS_PID {
        0
    } else {
        u64::from(pid)
    }
}

impl Default for ThreadGroupTable {
    fn default() -> Self {
        Self::new()
    }
}

impl ThreadGroupTable {
    /// Construct an empty table.
    pub fn new() -> Self {
        Self {
            groups: LaneMap::new(source::THREAD_GROUP, u64::from),
            unit_to_group: LaneMap::new(source::GROUP_UNIT, UnitId::raw),
            finished_units: LaneMap::new(source::GROUP_FINISHED_UNIT, UnitId::raw),
            thread_id_to_unit: LaneMap::new(source::GROUP_THREAD_ID, u64::from),
            next_id: 1,
            raw_limits: LaneMap::new(source::SPU_LIMITS, split_object),
        }
    }
}

#[cfg(test)]
#[path = "tests/thread_group_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/thread_group_event_tests.rs"]
mod event_tests;

#[cfg(test)]
#[path = "tests/thread_group_restart_tests.rs"]
mod restart_tests;
