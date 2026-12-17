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
/// The console shows the same 3 cycles after other GPR results:
/// - `ppu_issue_victim_hit`, in cycles per link of a chain of L1 hits:
///   `ld; add` takes 7, `ld; add; add` 9, and `ld; mulld; add` 21.
/// - `ppu_issue_miss_chain`: an `addi` takes 3 cycles more to an `ld`'s
///   or an `std`'s address than to a dependent `addi`. A chain of `ldu`
///   or of `stdu` takes 5 cycles per link.
/// - `ppu_issue_address_forms` and `ppu_issue_address_flush`: the same for
///   a `dcbt`, `dcbtst`, `dcbf`, `dcbst`, `dcbz`, `lwz`, `stfd`, `lvx` or
///   `stvx` address.
///
/// The result of a load that misses the L1 takes no such cycles. In
/// `ppu_issue_miss_chain` a chain of `ld 12,8(12)` over L1 sets takes 40
/// cycles per link, and with an `add` between the loads 46.
pub const PPU_ADDRESS_USE_EXTRA_CYCLES: u64 = 3;

/// [`PPU_L1_LOAD_USE_CYCLES`] for a chase over a shuffled 256 KB ring,
/// which the 32 KB L1 cannot hold and the 512 KB L2 can.
///
/// [CBE-Handbook p:135 s:6.1] the L1 data cache is 32 KB.
///
/// [CBE-Handbook p:139 s:6.1.5] the L2 cache is 512 KB.
pub const PPU_L2_LOAD_USE_CYCLES: u64 = 41;

/// [`PPU_L1_LOAD_USE_CYCLES`] for a chase over a shuffled 8 MB ring,
/// which neither cache can hold.
pub const PPU_MEMORY_LOAD_USE_CYCLES: u64 = 443;

/// The cycles from a caching-inhibited load of RSX local memory to an
/// instruction that uses its result.
///
/// The documents do not give the cycles. In the console captures:
/// - `ppu_issue_touch_inhibited_wait`: a load whose result feeds a
///   multiply chain adds 1583.5 cycles to a pass;
/// - `ppu_issue_derat_inhibited`: a pass with a load whose result nothing
///   uses takes 1563 to 1614 cycles, by the load's address, though the
///   pass alone takes 576.
///
/// So the instructions after the load run on while it is out, and the
/// next load waits for it.
///
/// [CBE-Handbook p:248 s:9.5.2] Imprecise machine checks perform better for caching-inhibited loads.
///
/// [CBE-Handbook p:305 s:10.4.2] With precise machine checks enabled, a caching-inhibited load blocks the instructions after it at dispatch until its data returns.
///
/// If such a block held a pass, the pass would take the trip plus its own
/// cycles, about 2160. So the console runs with imprecise machine checks.
pub const PPU_INHIBITED_LOAD_USE_CYCLES: u64 = 1583;

/// The cycles from a caching-inhibited store reaching the bus to a
/// caching-inhibited load after it that can issue.
///
/// [CBE-Handbook p:189 s:7.7.2.1] Read and write commands to an IOIF go out on it in the order they are performed on the EIB.
///
/// The documents do not give the cycles. In the
/// `ppu_issue_inhibited_store_pending` capture, a load of RSX local
/// memory issued after a store there and 32 independent `addi` costs a
/// pass 524 and 555 cycles more in two runs than the same load with no
/// store before it: 540 on average. The issue model sends that load 32
/// cycles after the store.
pub const PPU_INHIBITED_STORE_LOAD_CYCLES: u64 = 540 + 32;

/// The cycles from the data of a caching-inhibited load to the next
/// caching-inhibited load, when an `eieio` comes between them.
///
/// The documents do not give the cycles. In the
/// `ppu_issue_inhibited_store_order` capture, a pass with a load of RSX
/// local memory and then an `eieio` takes 1681.9 and 1699.0 cycles in
/// two runs, and the same load alone in a block the data ERAT holds
/// 1564.6 and 1564.4. That is 126 more on average.
pub const PPU_INHIBITED_EIEIO_CYCLES: u64 = 126;

/// The cycles from a caching-inhibited store reaching the bus to a `sync`
/// after it that can start.
///
/// The documents do not give the cycles. In the
/// `ppu_issue_inhibited_store_done` capture, a store of RSX local memory
/// adds 146 cycles to a `sync` after it, against the `sync` alone. The
/// store still in the store queue adds [`PPU_SYNC_STORE_CYCLES`] of them
/// after the `sync` starts.
pub const PPU_INHIBITED_STORE_DONE_CYCLES: u64 = 146 - PPU_SYNC_STORE_CYCLES;

/// The fewest cycles between two touches' requests to memory.
///
/// [CBE-Handbook p:146 s:6.1.6.2] the data-prefetch engine requests one
/// cache line at a time.
///
/// In the `ppu_issue_touch_flush` capture a chase through an 8 MB ring
/// that touches each line eight lines ahead takes 279.0 cycles for four
/// loads. With `dcbtst` it takes 285.0: about 70 cycles per line. The chase
/// alone takes 403 cycles per load.
pub const PPU_TOUCH_INTERVAL_CYCLES: u64 = 70;

/// The fewest cycles between a touch of a line the L2 holds and the next
/// touch's request.
///
/// In the `ppu_issue_touch_forms` capture a chase through a 256 KB ring
/// that touches each line eight lines ahead takes 9.2 cycles per load. The
/// chase alone takes [`PPU_L2_LOAD_USE_CYCLES`].
pub const PPU_TOUCH_L2_INTERVAL_CYCLES: u64 = 9;

/// The fewest cycles between two touches that take a request. A load
/// after the touches waits for the last of them to take its request. The
/// thread does not wait for it.
///
/// In the `ppu_issue_touch_load_wait` capture, eight touches of memory
/// lines in other L1 sets add 69 and 78 cycles to a pass that loads none
/// of their lines: about 9 cycles for each touch after the first. One
/// such touch adds at most 5.
///
/// In the `ppu_issue_touch_miss_wait` capture, the same eight touches
/// with no load after them add nothing to the pass.
pub const PPU_TOUCH_ISSUE_INTERVAL_CYCLES: u64 = 9;

/// The touches whose requests can be on their way at once. A touch that
/// sends a request when that many are on their way holds the thread
/// until the line of the first of them arrives.
///
/// [CBE-Handbook p:134 s:6.1.2.2] The data prefetch engine holds 8 `dcbt` instructions.
///
/// In the `ppu_issue_touch_run` capture, a pass of N touches of memory
/// lines in a row costs, in the faster of the two rounds' fastest runs:
/// - with N of 4 or 8, less than 100 cycles more than with no touch;
/// - with N of 10, about 370 cycles more than with N of 8: the ninth
///   touch waits for the first touch's line from memory.
///
/// A touch after that waits [`PPU_TOUCH_FULL_INTERVAL_CYCLES`] instead.
pub const PPU_TOUCH_QUEUE_ENTRIES: usize = 8;

/// The read-and-claim machines of the L2 that the touches of both PPE
/// threads keep busy before a load's fetch from memory stops waiting for
/// them.
///
/// [CBE-Handbook p:143 s:6.1.5.6] The PR field of the CIU_ModeSetup register limits the read-and-claim machines that prefetches use.
///
/// The documents do not give the limit the console sets. In the
/// `ppu_issue_touch_miss_wait` capture, eight touches of memory lines add
/// about the same cycles to a pass whose load from memory follows them as
/// to a pass whose load of an L2 line does. So the touches leave the load
/// a free machine, and the limit is below [`PPU_L2_RC_MACHINES`]. CellGov
/// takes the highest such limit.
///
/// [`PPU_L2_RC_MACHINES`]: super::PPU_L2_RC_MACHINES
pub const PPU_TOUCH_RC_MACHINES: usize = 5;

/// The cycles from one touch that a full touch queue held to the next
/// such touch.
///
/// The documents do not say what holds a touch past a full queue. The
/// captures time a pass of N touches of memory lines in a row. For each
/// N, the figures take the faster of the two rounds' fastest runs:
/// - `ppu_issue_touch_run`: 4942 cycles more with N of 128 than with N of
///   10, about 42 per touch;
/// - `ppu_issue_touch_run_loads`: 3995 cycles more with N of 128 than
///   with N of 32, about 42 per touch.
///
/// CellGov still sends the touches' requests [`PPU_TOUCH_INTERVAL_CYCLES`]
/// apart. The console sends them wider apart. In
/// `ppu_issue_touch_run_loads`:
/// - the 128 touches hold the thread about 5450 cycles;
/// - a load of an L1 line after them adds about 3790 cycles more, since
///   it waits for the last touch's request;
/// - so the last request goes about 9240 cycles after the first, about
///   73 cycles per request.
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
/// [CBE-Handbook p:134 s:6.1.2.2] The data prefetch engine holds 8 `dcbt` instructions.
///
/// The documents do not say what the PPE does with a load of a line that
/// a touch still brings. The `ppu_issue_touch_queue` capture times a
/// load after a touch of its line and then N touches of other lines in
/// its set. It shows:
/// - with N from 1 to 6, the load costs about what the N touches cost
///   it with no touch of its line;
/// - with N of 7 or 8, or N of 6 and a second touch of the load's line,
///   the load waits for its line's touch alone;
/// - touches in other sets do not count, and the spacing of the touches
///   does not change the count.
///
/// In the `ppu_issue_touch_hit_count` capture, a touch that finds its
/// line in the L1 set does not count.
pub const PPU_L1_SET_TOUCH_LIMIT: usize = 8;

/// The cycles that a touch whose effective address misses the data ERAT
/// holds the thread.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// The documents do not give the cycles for a data access. In the
/// `ppu_issue_touch_page` capture, in cycles a pass of an L1-hit chain:
/// - a touch of a memory line in a 4 KB block that no touch before used
///   adds 30, in the chain's L1 set or in a set that no load uses;
/// - a touch of a memory line 256 bytes after the touch before adds 4;
/// - a load of an L2 line in a new 4 KB block takes 24 more than in a
///   block that the ERAT holds.
///
/// In the `ppu_issue_victim_choice` capture, a touch of a memory line in
/// a new block adds 32, and a load that hits the touch's L1 set before
/// the reload returns adds 1.
pub const PPU_TOUCH_DERAT_MISS_CYCLES: u64 = 32;

/// The cycles that a touch that a caching-inhibited page cancels holds
/// the thread when its effective address misses the data ERAT.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// The documents do not give the cycles. In the
/// `ppu_issue_derat_inhibited` and `ppu_issue_derat_inhibited_pairs`
/// captures, in cycles a pass of an L1-hit chain:
/// - a cancelled touch adds 30, also in a block that the touch of an
///   earlier pass used;
/// - a cancelled touch after a caching-inhibited store to its block adds
///   nothing;
/// - a cancelled touch and then a store to its block add 30 when the
///   ERAT does not hold the block, and nothing when it does.
///
/// In the `ppu_issue_derat_cancelled_touch` capture, two cancelled
/// touches of one block add 60 and three add 91, whether or not earlier
/// passes used the block. A store and then two cancelled touches of its
/// block add 30 when the ERAT does not hold the block, and nothing when
/// it does. In the `ppu_issue_derat_cancelled_mixed` capture, a cancelled
/// touch, a store and a cancelled touch of one block add 30 when the ERAT
/// does not hold the block, and nothing when it does.
///
/// CellGov uses none of the last three loops of the
/// `ppu_issue_derat_inhibited_pairs` capture. Two of them time two
/// cancelled touches of one block and disagree: 33 and 61. The third runs
/// the capture's base loop again, and it takes 38 more than at first.
///
/// So an ERAT entry that a cancelled touch loads serves a later load or
/// store of its block, and not a later cancelled touch.
///
/// The probe's touch takes the place of a `nop`, so the hold is one
/// cycle more than what the touch adds to the pass, as for
/// [`PPU_CACHE_OP_DERAT_MISS_CYCLES`].
pub const PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES: u64 = 31;

/// The cycles that a cacheable load or store, or a caching-inhibited
/// load, whose effective address misses the data ERAT holds itself and
/// the instructions after it.
///
/// [CBE-Handbook p:82 s:4.2.4.2] A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation.
///
/// The documents give parts of the wait and leave out its total:
/// - [CBE-Handbook p:319 s:10.7.2.3] the PPE flushes the younger
///   instructions 10 cycles past IS2, and holds dispatch until the ERAT
///   reloads;
/// - [CBE-Handbook p:82 s:4.2.4.1] an I-ERAT miss takes 11 cycles to
///   translate in the MMU, and the D-ERAT works much the same.
///
/// In the `ppu_issue_derat_access` capture, an access in a 4 KB block
/// that the ERAT does not hold adds these cycles to a pass of an L1-hit
/// chain, against the same access in a block that the ERAT holds:
/// - a load of an L1 line, on the chain: 30;
/// - a load of an L2 line, on the chain or off it: 24;
/// - a store to an L2 line: 23.
///
/// The `ppu_issue_derat_memory` capture times three more accesses, in the
/// same way:
/// - a store to an L1 line: 23;
/// - a load of a line no cache holds, whose result nothing uses: 26;
/// - a store to a line no cache holds: 28.
///
/// The last two compare against loops whose accesses miss the ERAT once
/// in 32 passes. So a miss costs about 32/31 of each: 27.0 and 29.3.
///
/// In the `ppu_issue_derat_inhibited` capture, a load of RSX local
/// memory, which is caching-inhibited, adds 27 in the same way.
///
/// A load that misses the L2 does not take these cycles after its trip.
/// Its trip holds them instead:
/// - [`PPU_MEMORY_LOAD_ERAT_MISS_CYCLES`] when the ERAT misses;
/// - [`PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`], these cycles fewer, when the
///   ERAT holds the load's block.
///
/// With these cycles after the trip of each such load, the replays of
/// the `ppu_issue_line_cross`, `ppu_issue_touch_flush` and
/// `ppu_issue_vscr_miss` chases through memory take 30 to 163 cycles an
/// iteration more than the console.
pub const PPU_DERAT_MISS_CYCLES: u64 = 27;

/// The cycles from a load that misses the L2 and the data ERAT to a load
/// that uses its result as an address.
///
/// In the `ppu_issue_timing` capture, a chase over a shuffled 8 MB ring
/// takes 443.1 cycles per load ([`PPU_MEMORY_LOAD_USE_CYCLES`]). The
/// 64-entry ERAT holds 64 of the ring's 2048 4 KB blocks, so about one
/// load in 32 hits it and takes [`PPU_DERAT_MISS_CYCLES`] fewer. A load
/// that misses then takes 443.1 + 27 / 32, about 444.
pub const PPU_MEMORY_LOAD_ERAT_MISS_CYCLES: u64 = PPU_MEMORY_LOAD_USE_CYCLES + 1;

/// The cycles from a load that misses the L2 to a load that uses its
/// result as an address, when the data ERAT holds the load's 4 KB block.
///
/// The documents do not give the cycles. In the
/// `ppu_issue_touch_block_load` capture, a load of a memory line costs a
/// pass with an L1 hit and a multiply chain these cycles more than the
/// same pass with no such load:
/// - 433 to 439 in a block that the ERAT does not hold;
/// - 408 to 411 after a touch or a `dcbz` of another line of its block,
///   but 424 after the `dcbz` in the first of the capture's four rounds;
/// - 409 to 411 in the block that the touch of the pass before used.
///
/// So the trip of a load whose block the ERAT holds is shorter by about
/// [`PPU_DERAT_MISS_CYCLES`].
pub const PPU_MEMORY_LOAD_ERAT_HIT_CYCLES: u64 =
    PPU_MEMORY_LOAD_ERAT_MISS_CYCLES - PPU_DERAT_MISS_CYCLES;

/// The cycles that a cacheable load or store across a 4 KB block boundary
/// holds itself and the instructions after it, for each of its two blocks
/// that misses the data ERAT.
///
/// The documents do not give the total. In the `ppu_issue_derat_memory`
/// capture, an `ld` across the boundary adds 119 to a pass of an L1-hit
/// chain when the ERAT holds neither block, against the same access when
/// it holds both. In the `ppu_issue_derat_cross` capture, three plain
/// loads that miss add 60 together, and a block of a crossing `ld` that
/// misses adds 50 to the pass, the first or the second alike. A crossing
/// `ld` that misses both adds 94 there.
///
/// So misses that follow each other closely cost less each, and the
/// documents do not say why. They do not overlap:
/// [CBE-Handbook p:319 s:10.7.2.3] the PPE allows one outstanding D-ERAT
/// miss. CellGov charges each miss in full.
pub const PPU_DERAT_CROSS_MISS_CYCLES: u64 = 60;

/// The cycles that a `dcbz`, `dcbf`, `dcbst` or `icbi`, or a
/// caching-inhibited store, whose effective address misses the data ERAT
/// holds itself and the instructions after it. Each of them loads the
/// translation into the ERAT.
///
/// [CBE-Handbook p:81 s:4.2.4.1] Each main-storage access passes through an ERAT.
/// [CBE-Handbook p:145 s:6.1.6.1] The load-store unit translates the address of an `icbi` through the data ERAT.
///
/// The documents do not give the cycles. In the `ppu_issue_derat_cacheops`
/// capture, each of `dcbz`, `dcbf`, `dcbst` and `icbi` in a 4 KB block
/// that the ERAT does not hold adds 32 to a pass of an L1-hit chain,
/// against the same instruction in a block that the ERAT holds. A touch
/// of the same block right after it adds nothing more.
///
/// The `ppu_issue_derat_inhibited` and `ppu_issue_derat_inhibited_pairs`
/// captures time accesses to RSX local memory, which is
/// caching-inhibited, in the same way:
/// - a store adds 31, and a second store to its block adds nothing more;
/// - a load whose result nothing uses adds 27, so a caching-inhibited
///   load waits [`PPU_DERAT_MISS_CYCLES`] instead. A load there takes
///   [`PPU_INHIBITED_LOAD_USE_CYCLES`], and its time moves by tens of
///   cycles with the address.
pub const PPU_CACHE_OP_DERAT_MISS_CYCLES: u64 = 32;

/// The cycles from a `dcbf` to a load of the same line that can start.
///
/// [CBE-Handbook p:147 s:6.1.6.5] `dcbf` can complete before the
/// operation it causes completes.
///
/// In the `ppu_issue_touch_flush` capture a chase through a 16 KB ring
/// that flushes each line before its load takes 471 cycles per load. Each
/// load hits the data ERAT and reaches memory, which takes
/// [`PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`].
pub const PPU_DCBF_LINE_BUSY_CYCLES: u64 = 54;

/// The cycles from a `dcbst` to a load of the same line that can start.
///
/// In the `ppu_issue_touch_flush` capture a chase through a 16 KB ring
/// that stores each line back before its load takes 8 cycles per load. The
/// chase alone takes [`PPU_L1_LOAD_USE_CYCLES`].
pub const PPU_DCBST_LINE_BUSY_CYCLES: u64 = 3;

/// The cycles from a `dcbf` of a line a store modified to a load of the
/// same line that can start.
///
/// In the `ppu_issue_touch_forms` capture a chase through a 16 KB ring
/// that stores to each line and then flushes it before its load takes
/// 785 cycles per load. Each load hits the data ERAT and reaches memory.
pub const PPU_DCBF_MODIFIED_LINE_BUSY_CYCLES: u64 = 367;

/// The cycles from a `dcbst` of a line a store modified to a load of the
/// same line that can start.
///
/// In the `ppu_issue_touch_forms` capture a chase through a 16 KB ring
/// that stores to each line and then stores it back before its load
/// takes 58 cycles per load. With no `dcbst` it takes 14.
pub const PPU_DCBST_MODIFIED_LINE_BUSY_CYCLES: u64 = 52;

/// The cycles from a `dcbf` of a line the L2 does not hold to the first
/// cycle a later `sync` can start its hold.
///
/// [CBE-Handbook p:147 s:6.1.6.5] A `dcbf` makes all caches of all
/// processor elements write a modified copy of the line back and
/// invalidate it.
///
/// In the `ppu_issue_page_cross_alias` capture, a loop of `sync` and a
/// load takes 270.9 cycles per iteration. With a `dcbf` of a line that no
/// access of the loop reaches before the `sync`, it takes 381.1. A `dcbf`
/// of a line the L2 holds adds no such wait in the same capture. The
/// documents do not say why the two differ.
///
/// CellGov gives each such `dcbf` a read-and-claim machine of the L2 for
/// these cycles. In the `ppu_issue_store_hit_machines` capture, each loop
/// has a `sync` after its run of such `dcbf`. With a `sync` barrier after
/// the stores, a loop of seven such `dcbf` takes 110 cycles per iteration
/// more than a loop of six, and a loop of thirteen 110 more than a loop of
/// twelve. With an `lwsync` barrier, each of those steps is about 96 cycles.
/// The seventh and the thirteenth `dcbf` also wait
/// [`PPU_DCBF_MISS_RC_FULL_CYCLES`]. Each `dcbf` of a run after the first
/// waits [`PPU_L2_REQUEST_CYCLES`] after the one before it.
pub const PPU_DCBF_MISS_SYNC_CYCLES: u64 = 110;

/// The cycles from the issue of a `dcbf` of a line the L2 does not hold
/// to the cycle its request leaves the store queue.
///
/// [CBE-Handbook p:143 s:6.1.5.7] the L2 store queue takes requests that
/// are not stores, such as a `dcbz`, and does not gather them.
///
/// In the `ppu_issue_dcbf_miss_sync` capture, cycles per iteration:
/// - an `lwsync` right after such a `dcbf` takes 194.38, and alone 181.88;
/// - an `isync` right after such a `dcbf` takes 190.62, and alone 178.12.
///
/// In the `ppu_issue_dcbf_miss_barrier_near` capture, the cycles such a
/// `dcbf` adds to an `lwsync` fall with the dependent `addi` between them:
///
/// | `addi` between | 0 | 2 | 4 | 6 | 8 |
/// | --- | --- | --- | --- | --- | --- |
/// | cycles added | 12.5 | 8.1 | 4.4 | 0.6 | 0 |
///
/// The `ppu_issue_dcbf_miss_barrier_gap` capture adds none for 20 or more
/// `addi`, for an `lwsync` and for an `isync`. So an `lwsync` or an
/// `isync` holds the instructions after it from the cycle this `dcbf`'s
/// request leaves the store queue, and not for longer than that.
pub const PPU_DCBF_MISS_QUEUE_CYCLES: u64 = 13;

/// The cycles the L2 store queue takes to give the L2 one request: a store
/// to a line the L2 holds, or a `dcbf` of a line the L2 does not hold.
///
/// [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in, first out.
///
/// The documents give no time for one unload. In the
/// `ppu_issue_store_hit_machines` capture, each loop flushes lines the L2
/// does not hold, runs a `sync`, and stores to lines the L2 holds. The
/// loop of six lines takes more cycles per iteration than the loop of one:
/// - 46 with an `lwsync` after the stores, which waits for no request;
/// - 100 with a `sync` after the stores.
///
/// So each further `dcbf` adds about 9 cycles to a `sync`, and each
/// further store about 11.
///
/// A `dcbf` of a line the L2 holds adds no such cycles. In the
/// `ppu_issue_flush_miss_machines` capture, each loop first flushes the
/// lines it stores to. With no `sync` before the stores, the loop of six
/// lines takes 207 cycles per iteration more than the loop of one. The
/// issue model gives 226 with no request for those `dcbf`.
pub const PPU_L2_REQUEST_CYCLES: u64 = 10;

/// The cycles the L2 store queue takes to give the L2 the request of a
/// store to a line the L2 does not hold.
///
/// Cycles per iteration that a loop of six lines takes more than the loop
/// of one, on the console and in the issue model:
/// - `ppu_issue_store_miss_machines`, a flush of the stored lines, a
///   `sync`, the stores and a `sync`: 127 and 134;
/// - `ppu_issue_flush_miss_machines`, with a `sync` between the flush of
///   other lines and the stores: 182 and 184.
pub const PPU_L2_MISS_REQUEST_CYCLES: u64 = 24;

/// The cycles past a `sync`'s release that an L2 congruence class stays
/// closed to a store miss after two `dcbf` of modified lines in it before
/// that `sync`.
///
/// The documents give no castout time and no class rule for it.
/// [CBE-Handbook p:143 s:6.1.5.6] a castout machine can still work after
/// its read-and-claim machine finishes. These captures time the window:
/// - `ppu_issue_store_class_sep`: a pair of store misses in the class
///   takes 135 to 176 cycles per iteration more with any instruction
///   between the `sync` and the stores;
/// - `ppu_issue_store_class_race`: up to 96 dependent `addi` there cost
///   nothing more, and each `addi` past that costs about 2 cycles;
/// - `ppu_issue_store_class_queue`: a third store miss behind the pair
///   adds 169 cycles per iteration of a `sync` loop.
pub const PPU_DCBF_CLASS_PAIR_BUSY_CYCLES: u64 = 150;

/// The cycles past a `sync`'s release within which a store miss still
/// takes a class before its window of [`PPU_DCBF_CLASS_PAIR_BUSY_CYCLES`]
/// starts.
///
/// The store wins only when the class's second `dcbf` of a modified line
/// is the last `dcbf` before the `sync`. In the
/// `ppu_issue_store_class_race` capture's `lwsync` loops, a pair of store
/// misses runs fast with up to two `nop` between the `sync` and the
/// stores, and slow with three. It runs fast after a flush of A, B, A'
/// and slow after A, A', B.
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
/// In the `ppu_issue_load_hit_store` capture, 32 independent `addi` after
/// an `std` and an `ld` of the same doubleword take 63.0 to 64.8 cycles an
/// iteration. Alone they take 33.2 to 34.5, so they issue about 30 cycles
/// after the `std`.
pub const PPU_LOAD_HIT_STORE_RELEASE_CYCLES: u64 = 30;

/// The bytes of one store-queue entry.
///
/// [CBE-Handbook p:134 s:6.1.2.2] the store subunit contains a store
/// queue (STQ, 8 x 16-byte entries).
pub const PPU_STORE_ENTRY_BYTES: u64 = 16;

/// The cycles between two store-queue entries writing their bytes into
/// the cache.
///
/// Fitted to the `ppu_issue_multiple` capture's `stmw` and `lmw` pairs
/// on one line. The pairs of 4, 8 and 16 words take 85.94, 139.34 and
/// 174.53 cycles per iteration, and with this interval the issue model
/// gives 82, 120 and 196. No one interval fits both the 8- and 16-word
/// pairs, and 30 stays within 22 cycles of each.
pub const PPU_STORE_DRAIN_CYCLES: u64 = 30;

/// The cycles between two entries of one store as they leave the store queue.
///
/// Each entry that leaves frees its slot for a younger store.
/// In the `ppu_issue_store_queue_full` capture, 1 to 6 back-to-back
/// 128-byte `stmw r0` (8 entries each) take 72 to 78 cycles per store.
/// With this interval the issue model gives 74.5, which keeps each of
/// those loops within the console's spread. With
/// [`PPU_STORE_DRAIN_CYCLES`] the third store waits for the first and
/// the model gives 151.
pub const PPU_STORE_SLOT_DRAIN_CYCLES: u64 = 8;

/// The 16-byte entries a store can hold past the store queue.
///
/// A store holds them until it writes its bytes into the cache. They are:
/// - the 8 entries of the CIU store queue;
/// - the 8 entries of 64 bytes of the L2 store queue, 4 16-byte entries
///   each.
///
/// [CBE-Handbook p:134 s:6.1.2.2] the store subunit contains a store
/// queue (STQ, 8 x 16-byte entries); the L2 has a store queue (STQ, 8 x
/// 64-byte entries).
pub const PPU_STORE_WRITE_BACK_ENTRIES: usize = 8 + 8 * 4;

/// The cycles from a mispredicted branch's issue to the earliest issue
/// of the instruction at its correct target.
///
/// The probe runs one LCG step a round, then a branch on the LCG's top
/// bit, beside the same loop with a branch that is always taken. The
/// replay of the random loop through the issue model and its branch
/// history table takes the console's 38.7 cycles per iteration at this
/// penalty.
pub const PPU_BRANCH_MISS_CYCLES: u64 = 25;

/// The cycles a `sync` holds the instructions after it once every older
/// instruction completes, with the store queue empty.
///
/// [CBE-Handbook p:722 s:A.1.2] the IU holds a `sync` at issue until all
/// queues and pipelines drain. The `sync` then forces older stores out of
/// the store queues.
///
/// The barrier costs below come from three captures. Each capture times
/// a `bdnz` loop of the barrier alone and of the barrier after a store to
/// one line. The fastest run of the same loop moves between captures, so
/// the replay of each loop through the issue model takes a cost between
/// them.
///
/// | loop | `ppu_issue_fp_store_drain` | `ppu_issue_barrier_forms` | `ppu_issue_barrier_smt` |
/// | --- | --- | --- | --- |
/// | `sync` | 230 | 223 | 232 |
/// | `std; sync` | 265 | 269 | 265 |
/// | `lwsync` | 56 | 52 | 52 |
/// | `std; lwsync` | 70 | 63 | 63 |
/// | `isync` | 52 | | 48 |
/// | `std; isync` | 70 | | |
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
/// [CBE-Handbook p:140 s:6.1.5] the L2's read-and-claim queues take its
/// reloads and its store misses.
///
/// [CBE-Handbook p:208 s:8.4.1.1] a store that misses the L2 makes the
/// PPE read the line from memory on the EIB, as a load that misses does.
///
/// CellGov takes the cycles a load's trip to memory adds to its trip to
/// the L2. In the `ppu_issue_page_cross_store` capture, a `sync` after a
/// `stw` to a flushed line takes 312 cycles per iteration more than after
/// a `stw` to a line the L2 holds.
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
/// busy, and give no time for a reissue. In the
/// `ppu_issue_flush_miss_machines` capture, six store misses right after
/// six `dcbf` of lines the L2 does not hold take 1632 cycles per iteration.
/// The issue model gives 1648.
pub const PPU_STORE_MISS_RC_FULL_CYCLES: u64 = 80;

/// The cycles a store to a line the L2 does not hold adds to its fetch
/// when every read-and-claim machine of the L2 is busy at the cycle its
/// fetch can start ([`PPU_STORE_MISS_RC_FULL_CYCLES`]), and the machine
/// free first fetches a line for a store.
///
/// In the `ppu_issue_store_miss_machines` capture, a `sync` after a run of
/// seven store misses takes about 382 cycles per iteration more than after
/// six, less the same step of the run of hits. The issue model gives 381.
/// A store miss that waits for the fetch of an older store miss waits
/// longer than one that waits for a `dcbf`
/// ([`PPU_STORE_MISS_RC_FULL_CYCLES`]). The documents do not say why.
pub const PPU_STORE_MISS_RC_FULL_STORE_CYCLES: u64 = 200;

/// The cycles a load or a touch of a line the L2 does not hold adds to its
/// fetch when every read-and-claim machine of the L2 is busy at its issue,
/// and the machine free first fetches a line for a store.
///
/// The documents do not say what a miss does when every read-and-claim
/// machine is busy. In the `ppu_issue_load_miss_machines` capture, a load miss after
/// six store misses takes about 243 cycles per iteration more than after
/// five. Without this wait the issue model gives 114, and the value is the
/// difference.
pub const PPU_LOAD_MISS_RC_FULL_STORE_CYCLES: u64 = 129;

/// The cycles a `dcbf` of a line the L2 does not hold adds to its task
/// when every read-and-claim machine of the L2 is busy at the cycle the L2
/// takes its request.
///
/// In the `ppu_issue_store_hit_machines` capture, with an `lwsync` after
/// the stores, a loop of seven such `dcbf` takes 96 cycles per iteration
/// more than a loop of six. A loop of thirteen takes 96 more than a loop
/// of twelve. The issue model gives 62 for each step with no wait.
pub const PPU_DCBF_MISS_RC_FULL_CYCLES: u64 = 34;

/// The cycles a load or a touch of a line the L2 does not hold keeps a
/// read-and-claim machine of the L2, from the cycle it sends its request.
///
/// [CBE-Handbook p:140 s:6.1.5] The L2's read-and-claim queue takes its reloads and its store misses.
///
/// CellGov takes the cycles of a store miss's fetch. In the
/// `ppu_issue_load_miss_machines` capture, cycles per iteration:
/// - a `sync` after 8 load misses takes about 287 more than after 6;
/// - a load miss after 6 store misses takes about 243 more than after 5.
pub const PPU_LOAD_MISS_RC_CYCLES: u64 = PPU_STORE_MISS_FETCH_CYCLES;
