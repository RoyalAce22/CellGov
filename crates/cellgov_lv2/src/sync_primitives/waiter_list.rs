//! FIFO waiter list shared by LV2 synchronization tables.

use std::collections::VecDeque;

use cellgov_mem::lanes::ObjectLanes;

use crate::ppu_thread::PpuThreadId;
use crate::sync_primitives::errors::DuplicateEnqueue;

/// FIFO list of PPU threads parked on a single synchronization primitive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaiterList {
    queue: VecDeque<PpuThreadId>,
}

impl WaiterList {
    /// Construct an empty list.
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
        }
    }

    /// Adds `id` to the waiter list.
    ///
    /// The duplicate check scans the list in O(n) time.
    ///
    /// # Errors
    /// Returns [`DuplicateEnqueue`] if `id` is already in the list.
    #[must_use = "duplicate enqueue is a programming error; the caller must handle it"]
    pub fn enqueue(&mut self, id: PpuThreadId) -> Result<(), DuplicateEnqueue> {
        if self.queue.iter().any(|&existing| existing == id) {
            return Err(DuplicateEnqueue { id });
        }
        self.queue.push_back(id);
        Ok(())
    }

    /// Removes and returns the first waiter.
    pub fn dequeue_one(&mut self) -> Option<PpuThreadId> {
        self.queue.pop_front()
    }

    /// Drain all waiters in enqueue order.
    pub fn drain_all(&mut self) -> std::collections::vec_deque::Drain<'_, PpuThreadId> {
        self.queue.drain(..)
    }

    /// Whether `id` is currently parked.
    pub fn contains(&self, id: PpuThreadId) -> bool {
        self.queue.iter().any(|&existing| existing == id)
    }

    /// Removes the waiters in `threads` and returns their IDs in enqueue order.
    ///
    /// The other waiters keep their order.
    #[must_use = "the removed ids are the only record that these waiters were unparked"]
    pub fn remove_set(
        &mut self,
        threads: &std::collections::BTreeSet<PpuThreadId>,
    ) -> Vec<PpuThreadId> {
        let mut removed = Vec::new();
        self.queue.retain(|&id| {
            if threads.contains(&id) {
                removed.push(id);
                false
            } else {
                true
            }
        });
        removed
    }

    /// Removes `id` and keeps the other waiters in order.
    pub fn remove(&mut self, id: PpuThreadId) -> bool {
        if let Some(pos) = self.queue.iter().position(|&existing| existing == id) {
            self.queue.remove(pos);
            true
        } else {
            false
        }
    }

    /// Number of parked waiters.
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether the list is empty.
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Iterates over waiters in enqueue order.
    pub fn iter(&self) -> impl Iterator<Item = PpuThreadId> + '_ {
        self.queue.iter().copied()
    }

    /// Add the list's lanes to `lanes` and return the next free field.
    ///
    /// The list uses two fields:
    /// - `field` holds the length.
    /// - `field + 1` holds waiter `i` at slot `i`.
    pub fn push_lanes(&self, lanes: &mut ObjectLanes, field: u8) -> u8 {
        lanes.lane(field, 0, self.queue.len() as u64);
        for (slot, id) in self.queue.iter().enumerate() {
            lanes.lane(field + 1, slot as u64, id.raw());
        }
        field + 2
    }
}

#[cfg(test)]
#[path = "tests/waiter_list_tests.rs"]
mod tests;
