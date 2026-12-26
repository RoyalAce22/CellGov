//! Payload types for [`crate::Effect`].

use std::fmt;

use cellgov_sync::{BarrierId, MailboxId, SignalId};

const INLINE_CAP: usize = 16;

/// Bytes for a write effect.
///
/// Payloads of up to 16 bytes use inline storage. Larger payloads use the heap.
/// The commit pipeline checks the length against the target range.
/// A full trace records the write effect even when its payload is empty.
///
/// The debug form gives the number of bytes and no byte, because a payload
/// can hold the plain bytes of a program.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct WritePayload {
    storage: PayloadStorage,
}

impl fmt::Debug for WritePayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WritePayload({} bytes)", self.len())
    }
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum PayloadStorage {
    Inline { buf: [u8; INLINE_CAP], len: u8 },
    Heap(Vec<u8>),
}

impl WritePayload {
    /// Construct from owned bytes.
    #[inline]
    pub fn new(bytes: Vec<u8>) -> Self {
        if bytes.len() <= INLINE_CAP {
            let mut buf = [0u8; INLINE_CAP];
            buf[..bytes.len()].copy_from_slice(&bytes);
            Self {
                storage: PayloadStorage::Inline {
                    buf,
                    len: bytes.len() as u8,
                },
            }
        } else {
            Self {
                storage: PayloadStorage::Heap(bytes),
            }
        }
    }

    /// Copies bytes from a slice without allocation if the payload fits inline.
    #[inline]
    pub fn from_slice(src: &[u8]) -> Self {
        if src.len() <= INLINE_CAP {
            let mut buf = [0u8; INLINE_CAP];
            buf[..src.len()].copy_from_slice(src);
            Self {
                storage: PayloadStorage::Inline {
                    buf,
                    len: src.len() as u8,
                },
            }
        } else {
            Self {
                storage: PayloadStorage::Heap(src.to_vec()),
            }
        }
    }

    /// View the payload bytes.
    #[inline]
    pub fn bytes(&self) -> &[u8] {
        match &self.storage {
            PayloadStorage::Inline { buf, len } => &buf[..*len as usize],
            PayloadStorage::Heap(v) => v,
        }
    }

    /// Length in bytes.
    #[inline]
    pub fn len(&self) -> usize {
        match &self.storage {
            PayloadStorage::Inline { len, .. } => *len as usize,
            PayloadStorage::Heap(v) => v.len(),
        }
    }

    /// Reports whether the payload is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// One 32-bit mailbox message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct MailboxMessage(u32);

impl MailboxMessage {
    /// Construct from a raw 32-bit word.
    #[inline]
    pub const fn new(raw: u32) -> Self {
        Self(raw)
    }

    /// Return the raw 32-bit word.
    #[inline]
    pub const fn raw(self) -> u32 {
        self.0
    }
}

/// Synchronization target for [`crate::Effect::WaitOnEvent`].
///
/// The runtime handles DMA waits separately by request tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitTarget {
    /// Wait for a message to arrive in a mailbox.
    Mailbox(MailboxId),
    /// Wait for a signal notification register to satisfy a condition.
    Signal(SignalId),
    /// Wait at a barrier (or barrier-shaped sync primitive).
    Barrier(BarrierId),
}

/// Fault class reported in the execution result and used by the commit pipeline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaultKind {
    /// Commit pipeline rejected an effect during pre-commit validation.
    Validation,
    /// Unit raised a fault with an architecture-defined code.
    Guest(u32),
}

#[cfg(test)]
#[path = "tests/payload_tests.rs"]
mod tests;
