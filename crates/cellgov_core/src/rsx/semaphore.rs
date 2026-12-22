//! The semaphore offset registers of the RSX channel class (NV406E) and
//! the 3D class (NV4097).

/// Stores the offset registers for each class's semaphore release methods.
///
/// Each class keeps its own offset across drains. The runtime hashes both.
///
/// Facts: `hw.rsx.semaphore_offset_registers`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RsxSemaphoreOffsets {
    /// The channel-class offset register.
    pub nv406e: u32,
    /// The 3D-class offset register.
    pub nv4097: u32,
}

impl RsxSemaphoreOffsets {
    /// The registers' term of the sync-state sum, computed on read.
    pub fn sync_term(&self) -> u128 {
        cellgov_mem::lanes::value_term(cellgov_mem::lanes::source::RSX_SEM_OFFSET, 0, self)
    }
}

/// Field 1 holds the channel-class register, and field 2 holds the
/// 3D-class register. A zero register adds no lane.
impl cellgov_mem::lanes::LaneValue for RsxSemaphoreOffsets {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.nv406e));
        lanes.lane(2, 0, u64::from(self.nv4097));
    }
}

#[cfg(test)]
#[path = "tests/semaphore_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/semaphore_offset_classes_console_tests.rs"]
mod offset_classes_console_tests;
