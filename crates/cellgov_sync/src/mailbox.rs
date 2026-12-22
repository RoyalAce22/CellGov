//! Bounded FIFOs and ids for SPU mailboxes. The caller supplies the capacity
//! and handles full sends and empty receives.
//!
//! [CBE-Handbook p:533 s:19.6 Mailboxes Table 19-15] Each SPU outbound mailbox holds one word. The inbound mailbox holds four words.
//! [CBE-Handbook p:541 s:19.6.6.2 PPE Side] A PPE write to a full inbound mailbox loses message data without stalling the PPE.
//! [CBEA p:132 s:9.5 SPU Mailbox Channels] The SPU stalls on a full write channel or an empty read channel.

/// Opaque identifier for a mailbox instance.
/// Use `Option<MailboxId>` to represent an absent mailbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, derive_more::Display)]
#[display("{_0}")]
pub struct MailboxId(u64);

impl MailboxId {
    /// Construct from a raw value.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Underlying id for the trace and registry index.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl crate::registry::RegistryId for MailboxId {
    fn new(raw: u64) -> Self {
        Self::new(raw)
    }
    fn raw(self) -> u64 {
        Self::raw(self)
    }
}

/// Field 1 records the queue length. Field 2 indexes messages from the front.
impl cellgov_mem::lanes::LaneValue for Mailbox {
    fn lanes(&self, lanes: &mut cellgov_mem::lanes::ObjectLanes) {
        lanes.lane(1, 0, self.len() as u64);
        for (slot, &word) in self.iter().enumerate() {
            lanes.lane(2, slot as u64, u64::from(word));
        }
    }
}

/// Bounded FIFO for `u32` messages.
#[derive(Debug, Clone)]
pub struct Mailbox {
    queue: std::collections::VecDeque<u32>,
    capacity: usize,
}

impl Mailbox {
    /// Construct an empty mailbox with the given queue depth.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `capacity` is zero.
    #[inline]
    pub fn with_capacity(capacity: usize) -> Self {
        debug_assert!(capacity > 0, "Mailbox capacity must be nonzero");
        Self {
            queue: std::collections::VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Adds a message when space is available. Returns `false` without changing a full queue.
    /// A caller can use `false` to stall an SPU writing a blocking channel.
    ///
    /// [CBE-Handbook p:533 s:19.6 Mailboxes Table 19-15] outbound channels are write-blocking; full-send returns false here so the SPU exec layer can yield.
    #[inline]
    #[must_use = "a false return means the message was dropped or the SPU should stall"]
    pub fn try_send(&mut self, message: u32) -> bool {
        if self.queue.len() >= self.capacity {
            return false;
        }
        self.queue.push_back(message);
        true
    }

    /// Adds a PPE write to the SPU inbound mailbox and replaces the newest entry if full.
    ///
    /// [CBE-Handbook p:541 s:19.6.6.2 PPE Side] a PPE write to a full SPU_RdInMbox does not stall, and mailbox message data is lost.
    /// [CBE-Handbook p:535 s:19.6.2] a write to a full inbound mailbox overwrites the last value written to it.
    #[inline]
    pub fn force_send(&mut self, message: u32) {
        if self.queue.len() >= self.capacity {
            self.queue.pop_back();
        }
        self.queue.push_back(message);
    }

    /// Removes the oldest queued message, or returns `None` if the queue is empty.
    /// The SPU asks the commit pipeline to remove a message only after finding one.
    #[inline]
    pub fn try_receive(&mut self) -> Option<u32> {
        self.queue.pop_front()
    }

    /// Restores a message from [`Self::try_receive`] to the front of the queue.
    /// Returns `false` without changing a full queue.
    #[inline]
    #[must_use = "a false return means the message was not put back"]
    pub fn return_front(&mut self, message: u32) -> bool {
        if self.queue.len() >= self.capacity {
            return false;
        }
        self.queue.push_front(message);
        true
    }

    /// Inspect the oldest queued message without removing it.
    #[inline]
    pub fn peek(&self) -> Option<u32> {
        self.queue.front().copied()
    }

    /// Number of queued messages.
    #[inline]
    pub fn len(&self) -> usize {
        self.queue.len()
    }

    /// Whether the FIFO holds any messages.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// Whether the FIFO is at capacity.
    #[inline]
    pub fn is_full(&self) -> bool {
        self.queue.len() >= self.capacity
    }

    /// Returns the number of free slots.
    /// This is the `rchcnt` value for an SPU outbound mailbox channel and
    /// the `SPU_In_Mbox_Count` field in the PPE's `SPU_Mbox_Stat` for an inbound mailbox.
    ///
    /// [CBE-Handbook p:541 s:19.6.6.2 PPE Side] SPU_In_Mbox_Count is the number of available entries the PPE may safely write before overrun.
    #[inline]
    pub fn remaining_capacity(&self) -> usize {
        self.capacity - self.queue.len()
    }

    /// Configured queue depth.
    #[inline]
    pub fn capacity(&self) -> usize {
        self.capacity
    }

    /// Iterates from front to back without allocation for the state hash.
    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = &u32> + '_ {
        self.queue.iter()
    }
}

#[cfg(test)]
#[path = "tests/mailbox_tests.rs"]
mod tests;
