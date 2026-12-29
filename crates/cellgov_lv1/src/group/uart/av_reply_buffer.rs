//! The bytes that the AV manager's reply buffer keeps from earlier writes.
//!
//! The AV manager writes the replies to each write from the start of one
//! buffer, and never clears it. The description of an AV multi output ends in
//! four bytes that the AV manager does not set, so the partition reads there
//! what an earlier reply left.
//!
//! Facts: `lv1.uart.av_manager.reply_buffer_kept`,
//! `lv1.uart.av_manager.reply_buffer_new`.

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};

use super::registration::AV_REPLY_BUFFER_SOURCE;

/// The bytes of the AV manager's reply buffer, up to the last one that is
/// not 0.
///
/// The AV manager does not clear the new buffer, and no source gives its
/// first bytes. CellGov chose 0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct AvReplyBuffer(Vec<u8>);

impl AvReplyBuffer {
    /// The four bytes at `offset`.
    pub(super) fn word(&self, offset: usize) -> [u8; 4] {
        std::array::from_fn(|i| self.0.get(offset + i).copied().unwrap_or(0))
    }

    /// Stores the replies `replies` at the start of the buffer. The bytes
    /// after them keep their values.
    pub(super) fn store(&mut self, replies: &[u8]) {
        if self.0.len() < replies.len() {
            self.0.resize(replies.len(), 0);
        }
        self.0[..replies.len()].copy_from_slice(replies);
        let used = self.0.iter().rposition(|&byte| byte != 0);
        self.0.truncate(used.map_or(0, |last| last + 1));
    }

    /// The sync-state term of the buffer, or 0 when each byte is 0.
    pub(super) fn sync_term(&self) -> u128 {
        if self.0.is_empty() {
            0
        } else {
            lanes::value_term(AV_REPLY_BUFFER_SOURCE, 0, self)
        }
    }
}

/// Field 1: the bytes as big-endian doublewords, one slot each in order. The
/// last doubleword holds 0 in each byte past the last one kept.
impl LaneValue for AvReplyBuffer {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        for (slot, chunk) in (0u64..).zip(self.0.chunks(8)) {
            let mut doubleword = [0; 8];
            doubleword[..chunk.len()].copy_from_slice(chunk);
            lanes.lane(1, slot, u64::from_be_bytes(doubleword));
        }
    }
}

#[cfg(test)]
#[path = "tests/av_reply_buffer_hash_tests.rs"]
mod hash_tests;
