//! The commands that wait behind a translation fault of their own MFC.
//!
//! A faulted command does not suspend its queue. The queue holds only the
//! commands that depend on it, and runs the others.
//!
//! The queue does not hold a command with an error in its opcode, tag, size
//! or addresses. The MFC raises that error while the commands ahead of it
//! wait. The console shows this for the addresses and the tag, and CellGov
//! does the same for the opcode and the size. A bad list element is
//! different: it waits for the elements ahead of it.
//!
//! Facts: `hw.mfc.command_error.behind_fault`, `hw.mfc.list_fault.bad_size`.
//!
//! [CBEA p:226 s:15.9] while a translation fault is outstanding, the MFC can go on with other commands, but not with one that depends on the command that waits.
//! [CBE-Handbook p:117 s:4.3.7.1] the MFC serves hits while one translation fault is outstanding, and stalls each command that misses.

use std::collections::{BTreeMap, BTreeSet};

use crate::request::MfcOrdering;
use cellgov_ps3_abi::hw::spu::MfcTagId;

/// One queued entry: a transfer, or a refused command.
pub(crate) struct Entry {
    pub(crate) tag: Option<MfcTagId>,
    pub(crate) ordering: MfcOrdering,
    /// It is the last queued entry of its command.
    pub(crate) last: bool,
    /// It is a translation fault that the queue reached.
    pub(crate) faulted: bool,
    /// It is a refused storage control command
    /// ([`crate::command::InvalidMfcCommand::is_storage_control`]).
    pub(crate) storage_control: bool,
    /// It is a refused command whose error is no translation fault.
    pub(crate) command_error: bool,
}

impl Entry {
    /// The bit of its tag group, or bit 32 when it has none.
    fn tag_bit(&self) -> u64 {
        self.tag.map_or(1 << 32, |tag| u64::from(tag.status_bit()))
    }
}

/// The sequences of the entries that a translation fault marks.
#[derive(Default)]
pub(crate) struct Holds {
    /// The entries that the queue does not process. Each one depends on a
    /// faulted command, or is the rest of one.
    pub(crate) held: BTreeSet<u64>,
    /// The entries of each faulted command that is no barrier for the later
    /// commands: every one but a storage control command.
    pub(crate) faulted: BTreeSet<u64>,
}

/// The commands of one queue that a scan passed and that do not
/// complete.
#[derive(Default)]
struct Ahead {
    /// The tag groups of these commands.
    tags: u64,
    /// The tag groups with a held tag barrier or a faulted storage control
    /// command.
    barrier_tags: u64,
    /// A barrier command is held.
    queue_barrier: bool,
}

impl Ahead {
    /// Whether the command that starts with `entry` waits for one of these
    /// commands.
    ///
    /// A faulted tag barrier holds no later command, because the later
    /// commands wait only for the commands ahead of the barrier. A storage
    /// control command is the exception.
    /// [CBEA p:62 s:7.7] a later command of the tag group starts only after the storage control command completes.
    /// [CBEA p:69 s:7.9] a barrier orders the command and every later command of its tag group after the preceding commands of the group.
    /// [CBEA p:72 s:7.9.3] subsequent commands in the queue begin when the barrier command completes.
    fn hold(&self, entry: &Entry) -> bool {
        let tag = entry.tag_bit();
        self.queue_barrier
            || self.barrier_tags & tag != 0
            || match entry.ordering {
                MfcOrdering::None => false,
                MfcOrdering::Fence | MfcOrdering::TagBarrier => self.tags & tag != 0,
                MfcOrdering::QueueBarrier => self.tags != 0,
            }
    }

    /// Adds a command. `bars` tells whether the barrier that it creates, if
    /// any, holds the later commands.
    fn pass(&mut self, tag: u64, ordering: MfcOrdering, bars: bool) {
        self.tags |= tag;
        match ordering {
            MfcOrdering::TagBarrier if bars => self.barrier_tags |= tag,
            MfcOrdering::QueueBarrier if bars => self.queue_barrier = true,
            _ => {}
        }
    }
}

impl Holds {
    /// Adds the marks of one queue, whose `entries` are in the order that
    /// the queue took them.
    pub(crate) fn mark(&mut self, entries: &BTreeMap<u64, Entry>) {
        let mut ahead = Ahead::default();
        let mut entries = entries.iter().peekable();
        while let Some(&(_, first)) = entries.peek() {
            // One command queues its entries together. The first one
            // carries the ordering of the command.
            let held = ahead.hold(first);
            let (tag, ordering) = (first.tag_bit(), first.ordering);
            // A storage control command queues one entry.
            let storage_control = first.storage_control;
            let mut own = Vec::new();
            let mut faulted = false;
            for (&seq, entry) in entries.by_ref() {
                // A bad list element raises only after the elements ahead
                // of it.
                let raises = entry.command_error && own.is_empty();
                if entry.faulted {
                    faulted = true;
                } else if faulted || (held && !raises) {
                    self.held.insert(seq);
                }
                own.push(seq);
                if entry.last {
                    break;
                }
            }
            if faulted && !storage_control {
                self.faulted.extend(own);
            }
            if held || faulted {
                ahead.pass(tag, ordering, held || storage_control);
            }
        }
    }
}

#[cfg(test)]
#[path = "tests/queue_fault_hold_tests.rs"]
mod tests;
