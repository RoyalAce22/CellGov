//! Guest-facing PPU thread id and its monotonic allocator.

/// Guest-facing PPU thread id.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PpuThreadId(u64);

impl PpuThreadId {
    /// The primary thread's reserved id; [`PpuThreadIdAllocator`]
    /// never returns this value.
    pub const PRIMARY: PpuThreadId = PpuThreadId(0x0100_0000);

    /// Construct a thread id from a raw u64.
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Raw u64 value.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// Monotonic allocator for child-thread ids.
#[derive(Debug, Clone)]
pub struct PpuThreadIdAllocator {
    /// Next child id, or `None` after the allocator returns `u64::MAX`.
    next: Option<u64>,
}

/// Field 1 records whether another id exists. Field 2 records that id or zero.
impl cellgov_mem::lanes::LaneValue for PpuThreadIdAllocator {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.next.is_some()));
        lanes.lane(2, 0, self.next.unwrap_or(0));
    }
}

impl PpuThreadIdAllocator {
    /// Starts child-thread allocation at `PpuThreadId(0x0100_0001)`.
    pub fn new() -> Self {
        Self {
            next: Some(PpuThreadId::PRIMARY.raw() + 1),
        }
    }

    /// Allocates the next child id and returns `None` after it returns `u64::MAX`.
    pub fn allocate(&mut self) -> Option<PpuThreadId> {
        let cur = self.next?;
        self.next = cur.checked_add(1);
        Some(PpuThreadId(cur))
    }

    /// Peek the id that the next `allocate` would return.
    pub fn peek(&self) -> Option<PpuThreadId> {
        self.next.map(PpuThreadId)
    }
}

impl Default for PpuThreadIdAllocator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "tests/id_tests.rs"]
mod tests;
