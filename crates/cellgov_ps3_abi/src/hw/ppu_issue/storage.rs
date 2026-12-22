//! The costs of the PPE's loads, stores, cache operations and storage
//! barriers, and of the misses behind them.

/// The cycles from a load that hits the L1 data cache to a load that uses
/// its result as an address.
pub const PPU_L1_LOAD_USE_CYCLES: u64 = 5;

/// The cycles that a load or store waits for a GPR it reads as an
/// address, beyond the wait of a dependent fixed-point operation.
///
/// [CBE-Handbook p:716 s:A.1.2] a load takes 5 cycles to a dependent load
/// and 2 cycles to a dependent FXU operation.
///
/// The console shows the same 3 cycles after other GPR results. The
/// result of a load that misses the L1 takes no such cycles.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L1 data cache`.
pub const PPU_ADDRESS_USE_EXTRA_CYCLES: u64 = 3;

/// [`PPU_L1_LOAD_USE_CYCLES`] for a chase over a shuffled 256 KB ring,
/// which the 32 KB L1 cannot hold and the 512 KB L2 can.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, sections `The L1 data cache` and `The L2 cache`.
pub const PPU_L2_LOAD_USE_CYCLES: u64 = 41;

/// [`PPU_L1_LOAD_USE_CYCLES`] for a chase over a shuffled 8 MB ring,
/// which neither cache can hold.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Memory`.
pub const PPU_MEMORY_LOAD_USE_CYCLES: u64 = 443;

/// The cycles from a caching-inhibited load of RSX local memory to an
/// instruction that uses its result.
///
/// The console runs with imprecise machine checks. The instructions after
/// the load continue to issue while it is out, and the next load waits
/// for it. The value comes from the `ppu_issue_touch_inhibited_wait`
/// capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Caching-inhibited accesses`.
pub const PPU_INHIBITED_LOAD_USE_CYCLES: u64 = 1583;

/// The cycles from a caching-inhibited store reaching the bus to a
/// caching-inhibited load after it that can issue.
///
/// [CBE-Handbook p:189 s:7.7.2.1] Read and write commands to an IOIF go out on it in the order they are performed on the EIB.
///
/// The value is the cost that the `ppu_issue_inhibited_store_pending`
/// capture measures, plus the 32 cycles by which the issue model sends
/// the capture's load after the store.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Caching-inhibited accesses`.
pub const PPU_INHIBITED_STORE_LOAD_CYCLES: u64 = 540 + 32;

/// The cycles from the data of a caching-inhibited load to the next
/// caching-inhibited load, when an `eieio` comes between them.
///
/// The value comes from the `ppu_issue_inhibited_store_order` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Caching-inhibited accesses`.
pub const PPU_INHIBITED_EIEIO_CYCLES: u64 = 126;

/// The cycles from a caching-inhibited store reaching the bus to a `sync`
/// after it that can start.
///
/// The `ppu_issue_inhibited_store_done` capture gives the total that the
/// store adds to the `sync`. The store still in the store queue adds
/// [`PPU_SYNC_STORE_CYCLES`] of them after the `sync` starts.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Caching-inhibited accesses`.
pub const PPU_INHIBITED_STORE_DONE_CYCLES: u64 = 146 - PPU_SYNC_STORE_CYCLES;

/// The fewest cycles between two touches' requests to memory.
///
/// [CBE-Handbook p:146 s:6.1.6.2] the data-prefetch engine requests one
/// cache line at a time.
///
/// The value comes from the `ppu_issue_touch_flush` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data prefetch engine`.
pub const PPU_TOUCH_INTERVAL_CYCLES: u64 = 70;

/// The fewest cycles between a touch of a line the L2 holds and the next
/// touch's request.
///
/// The value comes from the `ppu_issue_touch_forms` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 cache`.
pub const PPU_TOUCH_L2_INTERVAL_CYCLES: u64 = 9;

/// The fewest cycles between two touches that take a request. A load
/// after the touches waits for the last of them to take its request. The
/// thread does not wait for it.
///
/// The value comes from the `ppu_issue_touch_load_wait` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data prefetch engine`.
pub const PPU_TOUCH_ISSUE_INTERVAL_CYCLES: u64 = 9;

/// The touches whose requests can be on their way at once. A touch that
/// sends a request when that many are on their way holds the thread
/// until the line of the first of them arrives.
///
/// [CBE-Handbook p:134 s:6.1.2.2] The data prefetch engine holds 8 `dcbt` instructions.
///
/// A touch after that waits [`PPU_TOUCH_FULL_INTERVAL_CYCLES`] instead.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data prefetch engine`.
pub const PPU_TOUCH_QUEUE_ENTRIES: usize = 8;

/// The read-and-claim machines of the L2 that the touches of both PPE
/// threads keep busy before a load's fetch from memory stops waiting for
/// them.
///
/// [CBE-Handbook p:143 s:6.1.5.6] The PR field of the CIU_ModeSetup register limits the read-and-claim machines that prefetches use.
///
/// The documents do not give the limit that the console sets. The
/// `ppu_issue_touch_miss_wait` capture puts it below
/// [`PPU_L2_RC_MACHINES`], and CellGov takes the highest such limit.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
///
/// [`PPU_L2_RC_MACHINES`]: super::PPU_L2_RC_MACHINES
pub const PPU_TOUCH_RC_MACHINES: usize = 5;

/// The cycles from one touch that a full touch queue held to the next
/// such touch.
///
/// The value comes from the `ppu_issue_touch_run` and
/// `ppu_issue_touch_run_loads` captures. CellGov still sends the touches'
/// requests [`PPU_TOUCH_INTERVAL_CYCLES`] apart. The console sends them
/// wider apart, about 73 cycles per request.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data prefetch engine`.
pub const PPU_TOUCH_FULL_INTERVAL_CYCLES: u64 = 42;

/// The cycles after the last beat of a reload before its load-miss queue
/// entry can take another request.
///
/// [CBE-Handbook p:137 s:6.1.3.7] a load-miss queue entry takes a new request 7 cycles after the final data beat of its reload comes back from the L2.
pub const PPU_LOAD_MISS_ENTRY_REUSE_CYCLES: u64 = 7;

/// The touches in one set of the L1 data cache at which a load of a
/// line that a touch still brings stops waiting for the set's later
/// reloads.
///
/// Touches in other sets and touches that find their line in the L1 set
/// do not count. The documents do not say what the PPE does with such a
/// load. The value comes from the `ppu_issue_touch_queue` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L1 data cache`.
pub const PPU_L1_SET_TOUCH_LIMIT: usize = 8;

/// The cycles that a touch whose effective address misses the data ERAT
/// holds the thread.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// The documents do not give the cycles for a data access. The value
/// comes from the `ppu_issue_victim_choice` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data ERAT`.
pub const PPU_TOUCH_DERAT_MISS_CYCLES: u64 = 32;

/// The cycles that a touch that a caching-inhibited page cancels holds
/// the thread when its effective address misses the data ERAT.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// An ERAT entry that a cancelled touch loads serves a later load or
/// store of its block, and not a later cancelled touch. The probe's touch
/// takes the place of a `nop`, so the hold is one cycle more than what
/// the touch adds to the pass, as for [`PPU_CACHE_OP_DERAT_MISS_CYCLES`].
/// CellGov uses none of the last three loops of the
/// `ppu_issue_derat_inhibited_pairs` capture, which disagree.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data ERAT`.
pub const PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES: u64 = 31;

/// The cycles that a cacheable load or store, or a caching-inhibited
/// load, whose effective address misses the data ERAT holds itself and
/// the instructions after it.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// The documents give parts of the wait and leave out its total. The
/// value comes from the `ppu_issue_derat_access`,
/// `ppu_issue_derat_memory` and `ppu_issue_derat_inhibited` captures.
///
/// A load that misses the L2 does not take these cycles after its trip.
/// Its trip holds them instead:
/// - [`PPU_MEMORY_LOAD_ERAT_MISS_CYCLES`] when the ERAT misses;
/// - [`PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`], these cycles fewer, when the
///   ERAT holds the load's block.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data ERAT`.
pub const PPU_DERAT_MISS_CYCLES: u64 = 27;

/// The cycles from a load that misses the L2 and the data ERAT to a load
/// that uses its result as an address.
///
/// In the 8 MB chase of [`PPU_MEMORY_LOAD_USE_CYCLES`], the 64-entry ERAT
/// holds 64 of the ring's 2048 4 KB blocks. About one load in 32 hits it
/// and takes [`PPU_DERAT_MISS_CYCLES`] fewer, so a load that misses takes
/// about 1 cycle more than the chase's mean.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Memory`.
pub const PPU_MEMORY_LOAD_ERAT_MISS_CYCLES: u64 = PPU_MEMORY_LOAD_USE_CYCLES + 1;

/// The cycles from a load that misses the L2 to a load that uses its
/// result as an address, when the data ERAT holds the load's 4 KB block.
///
/// The documents do not give the cycles. The
/// `ppu_issue_touch_block_load` capture shows a trip shorter by about
/// [`PPU_DERAT_MISS_CYCLES`] than in a block that the ERAT does not hold.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Memory`.
pub const PPU_MEMORY_LOAD_ERAT_HIT_CYCLES: u64 =
    PPU_MEMORY_LOAD_ERAT_MISS_CYCLES - PPU_DERAT_MISS_CYCLES;

/// The cycles that a cacheable load or store across a 4 KB block boundary
/// holds itself and the instructions after it, for each of its two blocks
/// that misses the data ERAT.
///
/// [CBE-Handbook p:319 s:10.7.2.3] the PPE allows one outstanding D-ERAT
/// miss.
///
/// The documents do not give the total. The value comes from the
/// `ppu_issue_derat_memory` capture, in which the ERAT holds neither
/// block. In the `ppu_issue_derat_cross` capture, misses that follow each
/// other closely cost less each, and the documents do not say why.
/// CellGov charges each miss in full.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data ERAT`.
pub const PPU_DERAT_CROSS_MISS_CYCLES: u64 = 60;

/// The cycles that a `dcbz`, `dcbf`, `dcbst` or `icbi`, or a
/// caching-inhibited store, whose effective address misses the data ERAT
/// holds itself and the instructions after it. Each of them loads the
/// translation into the ERAT.
///
/// [CBE-Handbook p:145 s:6.1.6.1] The load-store unit translates the address of an `icbi` through the data ERAT.
///
/// The documents do not give the cycles. The value comes from the
/// `ppu_issue_derat_cacheops` capture. A caching-inhibited load waits
/// [`PPU_DERAT_MISS_CYCLES`] instead, and its use takes
/// [`PPU_INHIBITED_LOAD_USE_CYCLES`].
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The data ERAT`.
pub const PPU_CACHE_OP_DERAT_MISS_CYCLES: u64 = 32;

/// The cycles from a `dcbf` to a load of the same line that can start.
///
/// [CBE-Handbook p:147 s:6.1.6.5] `dcbf` can complete before the
/// operation it causes completes.
///
/// The value comes from the `ppu_issue_touch_flush` capture, in which
/// each load reaches memory and takes [`PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`].
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Data-cache block flushes`.
pub const PPU_DCBF_LINE_BUSY_CYCLES: u64 = 54;

/// The cycles from a `dcbst` to a load of the same line that can start.
///
/// The value comes from the `ppu_issue_touch_flush` capture, against
/// [`PPU_L1_LOAD_USE_CYCLES`].
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Data-cache block flushes`.
pub const PPU_DCBST_LINE_BUSY_CYCLES: u64 = 3;

/// The cycles from a `dcbf` of a line a store modified to a load of the
/// same line that can start.
///
/// The value comes from the `ppu_issue_touch_forms` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Data-cache block flushes`.
pub const PPU_DCBF_MODIFIED_LINE_BUSY_CYCLES: u64 = 367;

/// The cycles from a `dcbst` of a line a store modified to a load of the
/// same line that can start.
///
/// The value comes from the `ppu_issue_touch_forms` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Data-cache block flushes`.
pub const PPU_DCBST_MODIFIED_LINE_BUSY_CYCLES: u64 = 52;

/// The cycles from a `dcbf` of a line the L2 does not hold to the first
/// cycle a later `sync` can start its hold.
///
/// [CBE-Handbook p:147 s:6.1.6.5] A `dcbf` makes all caches of all
/// processor elements write a modified copy of the line back and
/// invalidate it.
///
/// The value comes from the `ppu_issue_page_cross_alias` capture. A
/// `dcbf` of a line the L2 holds adds no such wait. CellGov gives each
/// `dcbf` of a line the L2 does not hold a read-and-claim machine of the
/// L2 for these cycles. In a run of them:
/// - each `dcbf` after the first waits [`PPU_L2_REQUEST_CYCLES`] after the
///   one before it;
/// - a `dcbf` that finds every machine busy also waits
///   [`PPU_DCBF_MISS_RC_FULL_CYCLES`].
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, sections `Data-cache block flushes` and `The L2 read-and-claim machines`.
pub const PPU_DCBF_MISS_SYNC_CYCLES: u64 = 110;

/// The cycles from the issue of a `dcbf` of a line the L2 does not hold
/// to the cycle its request leaves the store queue.
///
/// [CBE-Handbook p:143 s:6.1.5.7] the L2 store queue takes requests that
/// are not stores, such as a `dcbz`, and does not gather them.
///
/// An `lwsync` or an `isync` holds the instructions after it from the
/// cycle this `dcbf`'s request leaves the store queue, and no longer.
/// The value comes from the `ppu_issue_dcbf_miss_sync` and
/// `ppu_issue_dcbf_miss_barrier_near` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Data-cache block flushes`.
pub const PPU_DCBF_MISS_QUEUE_CYCLES: u64 = 13;

/// The cycles the L2 store queue takes to give the L2 one request: a store
/// to a line the L2 holds, or a `dcbf` of a line the L2 does not hold.
///
/// [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in, first out.
///
/// A `dcbf` of a line the L2 holds adds no such cycles. The documents
/// give no time for one unload. The value comes from the
/// `ppu_issue_store_hit_machines` and `ppu_issue_flush_miss_machines`
/// captures.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The store queues`.
pub const PPU_L2_REQUEST_CYCLES: u64 = 10;

/// The cycles the L2 store queue takes to give the L2 the request of a
/// store to a line the L2 does not hold.
///
/// The value comes from the `ppu_issue_store_miss_machines` and
/// `ppu_issue_flush_miss_machines` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The store queues`.
pub const PPU_L2_MISS_REQUEST_CYCLES: u64 = 24;

/// The cycles past a `sync`'s release that an L2 congruence class stays
/// closed to a store miss after two `dcbf` of modified lines in it before
/// that `sync`.
///
/// The documents give no castout time and no class rule for it. The
/// value comes from the `ppu_issue_store_class_sep`,
/// `ppu_issue_store_class_race` and `ppu_issue_store_class_queue`
/// captures.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_DCBF_CLASS_PAIR_BUSY_CYCLES: u64 = 150;

/// The cycles past a `sync`'s release within which a store miss still
/// takes a class before its window of [`PPU_DCBF_CLASS_PAIR_BUSY_CYCLES`]
/// starts.
///
/// The store wins only when the class's second `dcbf` of a modified line
/// is the last `dcbf` before the `sync`. The value comes from the
/// `ppu_issue_store_class_race` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_DCBF_CLASS_PAIR_RACE_CYCLES: u64 = 3;

/// The cycles from a store to the load of the same bytes after it,
/// while the store is still in the store queue.
///
/// Four `std` and `ld` pairs on one doubleword, each `std` storing what
/// the `ld` before it loaded, take 194.5 cycles per iteration.
pub const PPU_LOAD_HIT_STORE_CYCLES: u64 = 49;

/// The cycles from a store to the issue of the instructions after a
/// load of the same bytes, while the store is still in the store queue.
///
/// The value comes from the `ppu_issue_load_hit_store` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The store queues`.
pub const PPU_LOAD_HIT_STORE_RELEASE_CYCLES: u64 = 30;

/// The bytes of one store-queue entry.
///
/// [CBE-Handbook p:134 s:6.1.2.2] the store queue of the CIU's store
/// subunit has 8 entries of 16 bytes.
pub const PPU_STORE_ENTRY_BYTES: u64 = 16;

/// The cycles between two store-queue entries writing their bytes into
/// the cache.
///
/// The value is a fit to the `stmw` and `lmw` pairs on one line of the
/// `ppu_issue_multiple` capture. No one interval fits both the 8- and
/// 16-word pairs, and this value stays within 22 cycles of each.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The store queues`.
pub const PPU_STORE_DRAIN_CYCLES: u64 = 30;

/// The cycles between two entries of one store as they leave the store queue.
///
/// Each entry that leaves frees its slot for a younger store. The value
/// comes from the `ppu_issue_store_queue_full` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The store queues`.
pub const PPU_STORE_SLOT_DRAIN_CYCLES: u64 = 8;

/// The 16-byte entries a store can hold past the store queue.
///
/// A store holds them until it writes its bytes into the cache. They are:
/// - the 8 entries of the CIU store queue;
/// - the 8 entries of 64 bytes of the L2 store queue, 4 16-byte entries
///   each.
///
/// [CBE-Handbook p:134 s:6.1.2.2] the store queue of the CIU's store
/// subunit has 8 entries of 16 bytes, and the store queue of the L2 has 8
/// entries of 64 bytes.
pub const PPU_STORE_WRITE_BACK_ENTRIES: usize = 8 + 8 * 4;

/// The cycles from a mispredicted branch's issue to the earliest issue
/// of the instruction at its correct target.
///
/// The probe runs one LCG step a round, then a branch on the LCG's top
/// bit. At this penalty, the replay of the loop through the issue model
/// and its branch history table takes the console's 38.7 cycles per
/// iteration.
pub const PPU_BRANCH_MISS_CYCLES: u64 = 25;

/// The cycles a `sync` holds the instructions after it once every older
/// instruction completes, with the store queue empty.
///
/// [CBE-Handbook p:722 s:A.1.2] the IU holds a `sync` at issue until all
/// queues and pipelines drain.
///
/// The `ppu_issue_fp_store_drain`, `ppu_issue_barrier_forms` and
/// `ppu_issue_barrier_smt` captures give each barrier cost of this
/// module. The fastest run of a loop moves between captures, so the
/// replay of each loop through the issue model takes a cost between them.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `Storage barriers`.
pub const PPU_SYNC_CYCLES: u64 = 229;

/// The cycles a `sync` holds the instructions after it beyond
/// [`PPU_SYNC_CYCLES`] while an older store is still in the store queue.
pub const PPU_SYNC_STORE_CYCLES: u64 = 34;

/// The cycles an `lwsync` holds the instructions after it once every
/// older instruction completes, with the store queue empty.
///
/// [CBE-Handbook p:722 s:A.1.2] an `lwsync` drains and forces older stores
/// out of the store queues as a `sync` does. Its broadcast onto the EIB
/// does not block.
pub const PPU_LWSYNC_CYCLES: u64 = 53;

/// The cycles an `lwsync` holds the instructions after it beyond
/// [`PPU_LWSYNC_CYCLES`] while an older store is still in the store queue.
pub const PPU_LWSYNC_STORE_CYCLES: u64 = 11;

/// The cycles an `isync` holds the instructions after it once every
/// older instruction completes, before its refetch, with the store queue
/// empty.
///
/// [CBE-Handbook p:723 s:A.1.2] the IU holds an `isync` at issue until
/// all queues and pipelines drain, and flushes when it completes.
pub const PPU_ISYNC_CYCLES: u64 = 17;

/// The cycles an `isync` holds the instructions after it beyond
/// [`PPU_ISYNC_CYCLES`] while an older store is still in the store queue.
pub const PPU_ISYNC_STORE_CYCLES: u64 = 17;

/// The cycles from the last issue cycle of a store to a line the L2 does
/// not hold to the cycle the L2 has that line from memory.
///
/// [CBE-Handbook p:208 s:8.4.1.1] a store that misses the L2 makes the
/// PPE read the line from memory on the EIB, as a load that misses does.
///
/// CellGov takes the cycles that a load's trip to memory adds to its trip
/// to the L2.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, sections `Memory` and `The L2 read-and-claim machines`.
pub const PPU_STORE_MISS_FETCH_CYCLES: u64 = PPU_MEMORY_LOAD_USE_CYCLES - PPU_L2_LOAD_USE_CYCLES;

/// The cycles a store to a line the L2 does not hold adds to its fetch
/// when every read-and-claim machine of the L2 is busy at the cycle its
/// fetch can start, and the machine free first does not fetch a line for
/// a store. That cycle is the cycle the L2 takes its request, or the end
/// of each fetch for a load or a touch that started by then, whichever is
/// later.
///
/// [CBE-Handbook p:143 s:6.1.5.6] An RC state machine does not acknowledge a miss while the castout machine is busy, and the CIU reissues the access.
///
/// The documents do not say what a miss does when every RC machine is
/// busy, and give no time for a reissue. The value comes from the
/// `ppu_issue_flush_miss_machines` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_STORE_MISS_RC_FULL_CYCLES: u64 = 80;

/// The cycles a store to a line the L2 does not hold adds to its fetch
/// when every read-and-claim machine of the L2 is busy at the cycle its
/// fetch can start ([`PPU_STORE_MISS_RC_FULL_CYCLES`]), and the machine
/// free first fetches a line for a store.
///
/// A store miss that waits for the fetch of an older store miss waits
/// longer than one that waits for a `dcbf`. The documents do not say why.
/// The value comes from the `ppu_issue_store_miss_machines` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_STORE_MISS_RC_FULL_STORE_CYCLES: u64 = 200;

/// The cycles a load or a touch of a line the L2 does not hold adds to its
/// fetch when every read-and-claim machine of the L2 is busy at its issue,
/// and the machine free first fetches a line for a store.
///
/// The value is the step that the `ppu_issue_load_miss_machines` capture
/// measures, less the step that the issue model gives without this wait.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_LOAD_MISS_RC_FULL_STORE_CYCLES: u64 = 129;

/// The cycles a `dcbf` of a line the L2 does not hold adds to its task
/// when every read-and-claim machine of the L2 is busy at the cycle the L2
/// takes its request.
///
/// The value is the step that the `ppu_issue_store_hit_machines` capture
/// measures, less the step that the issue model gives with no wait.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_DCBF_MISS_RC_FULL_CYCLES: u64 = 34;

/// The cycles a load or a touch of a line the L2 does not hold keeps a
/// read-and-claim machine of the L2, from the cycle it sends its request.
///
/// [CBE-Handbook p:140 s:6.1.5] The L2's read-and-claim queue takes its reloads and its store misses.
///
/// CellGov takes the cycles of a store miss's fetch. The
/// `ppu_issue_load_miss_machines` capture supports the value.
///
/// Facts: `docs/reference/facts/hw/ppu_storage.md`, section `The L2 read-and-claim machines`.
pub const PPU_LOAD_MISS_RC_CYCLES: u64 = PPU_STORE_MISS_FETCH_CYCLES;
