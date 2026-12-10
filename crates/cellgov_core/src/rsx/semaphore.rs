//! The semaphore offset registers of the RSX channel class (NV406E) and
//! the 3D class (NV4097).

/// The two semaphore offset registers that the semaphore release
/// methods read.
///
/// Each class keeps its own register:
///
/// - `NV406E_SEMAPHORE_OFFSET` sets [`Self::nv406e`], and
///   `NV406E_SEMAPHORE_RELEASE` reads it.
/// - `NV4097_SET_SEMAPHORE_OFFSET` sets [`Self::nv4097`], and
///   `NV4097_BACK_END_WRITE_SEMAPHORE_RELEASE` reads it.
///
/// The reference console keeps the two registers apart in either order
/// of the two offset methods, and each persists across flushes
/// (`rsx_semaphore_offset_classes`).
///
/// The registers persist across commit boundaries, because an offset
/// and its release can be in different drains. Both registers are in
/// the runtime sync-state hash.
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
