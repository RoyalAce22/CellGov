//! Records instruction-modification events in program order for detection of unsynchronized code fetches.
//!
//! Facts: `hw.ppu.coherence.instruction_sequence`.

/// One retired event of a unit that bears on code coherence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CodeEvent {
    /// The unit fetched the instruction at `pc`.
    ///
    /// A unit may omit a fetch from the 128-byte cache line of the
    /// previous fetch when no other event came between them.
    Fetch {
        /// The guest address of the fetched word.
        pc: u64,
    },
    /// The unit stored `len` bytes at `addr`.
    Store {
        /// The guest address of the first byte.
        addr: u64,
        /// The store width in bytes.
        len: u8,
        /// The stored bytes, in the low `len` bytes. The bits above them
        /// are zero.
        value: u128,
        /// Whether the store is one single-copy atomic access of a word
        /// or a doubleword [PPC-Book2 p:3 s:1.4].
        atomic: bool,
    },
    /// `dcbst` on the block that holds `addr`.
    Dcbst {
        /// The effective address the instruction named.
        addr: u64,
    },
    /// A heavyweight `sync`.
    Sync,
    /// `icbi` on the block that holds `addr`.
    Icbi {
        /// The effective address the instruction named.
        addr: u64,
    },
    /// `isync`.
    Isync,
    /// A context-synchronizing instruction distinct from [`Self::Isync`], such as `sc` [PPC-Book3 p:4 s:1.6.1].
    ///
    /// The runtime accepts this event at the end of the sequence only for code another unit modifies.
    ///
    /// Facts: `hw.ppu.coherence.reader_sequence`, `hw.ppu.coherence.sequence_order`.
    ContextSync,
}
