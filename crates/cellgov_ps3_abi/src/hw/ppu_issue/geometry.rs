//! The sizes of the PPE's caches, ERAT, queues and branch predictors.

/// The ways of the L1 data cache.
///
/// [CBE-Handbook p:135 s:6.1] 32 KB, 4-way set-associative, 128-byte
/// lines, write-through; a store that misses allocates no line.
pub const PPU_L1D_WAYS: usize = 4;

/// The sets of the L1 data cache: 32 KB over four ways of 128-byte
/// lines.
pub const PPU_L1D_SETS: usize = 64;

/// The ways of the data ERAT.
///
/// [CBE-Handbook p:79 s:4.2.1] Table 4-1: the D-ERAT has 64 entries, 2 ways of 32.
pub const PPU_DERAT_WAYS: usize = 2;

/// The congruence classes of the data ERAT. The low bits of the number
/// of the 4 KB block of an effective address pick the class.
///
/// [CBE-Handbook p:762 s:A.7.4] Data addresses 128 KB apart collide in the 2-way D-ERAT of 32 classes of 4 KB entries.
pub const PPU_DERAT_CLASSES: usize = 32;

/// The ways of the L2 cache.
///
/// [CBE-Handbook p:139 s:6.1.5] 512 KB, 8-way set-associative, 128-byte
/// lines, allocation on store miss.
pub const PPU_L2_WAYS: usize = 8;

/// The sets of the L2 cache: 512 KB over eight ways of 128-byte lines.
pub const PPU_L2_SETS: usize = 512;

/// The read-and-claim (RC) state machines of the L2. Each one works on
/// one reload, store miss or `dcbf` of a line the L2 does not hold at a
/// time.
///
/// [CBE-Handbook p:143 s:6.1.5.6] the L2 has six RC state machines.
pub const PPU_L2_RC_MACHINES: usize = 6;

/// The bytes of one cache line.
///
/// [CBE-Handbook p:135 s:6.1] 128-byte cache-line size.
pub const PPU_CACHE_LINE_BYTES: u64 = 128;

/// The entries of the store queue, which the threads share. Each entry
/// holds the bytes of one block of
/// [`PPU_STORE_ENTRY_BYTES`](super::PPU_STORE_ENTRY_BYTES).
///
/// [CBE-Handbook p:135 s:6.1] 16-entry store queue.
pub const PPU_STORE_QUEUE_ENTRIES: usize = 16;

/// The entries of a thread's branch history table.
///
/// [CBE-Handbook p:139 s:6.1.4] 4096 x 2-bit entries and 6 bits of
/// global branch history, and a 4-entry link stack, per thread.
pub const PPU_BHT_ENTRIES: usize = 4096;

/// The bits of a thread's global branch history.
pub const PPU_GLOBAL_HISTORY_BITS: u32 = 6;

/// The entries of a thread's link stack.
pub const PPU_LINK_STACK_ENTRIES: usize = 4;
