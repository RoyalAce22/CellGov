//! The store queue: the 16-byte entries a store takes, the room it waits
//! for, and the bytes each entry keeps until it writes them into the
//! cache.

use super::{
    Barrier, ClassBusy, Core, Kind, L2TaskKind, Op, Operand, Queued, Tables, NO_REG,
    PENDING_ENTRIES,
};
use cellgov_ps3_abi::hw::ppu_issue as k;

#[cfg(test)]
#[path = "tests/store_miss_sync_tests.rs"]
mod store_miss_sync_tests;

#[cfg(test)]
#[path = "tests/class_window_tests.rs"]
mod class_window_tests;

#[cfg(test)]
#[path = "tests/flush_miss_sync_tests.rs"]
mod flush_miss_sync_tests;

#[cfg(test)]
#[path = "tests/l2_request_tests.rs"]
mod l2_request_tests;

#[cfg(test)]
#[path = "tests/load_miss_sync_tests.rs"]
mod load_miss_sync_tests;

#[cfg(test)]
#[path = "tests/request_hold_tests.rs"]
mod request_hold_tests;

#[cfg(test)]
#[path = "tests/shared_machines_tests.rs"]
mod shared_machines_tests;

#[cfg(test)]
#[path = "tests/touch_machine_limit_tests.rs"]
mod touch_machine_limit_tests;

/// Holds RA, the register that an `stwu` across a sector updates, as an
/// address for [`k::PPU_SECTOR_CROSS_STWU_ADDRESS_CYCLES`] past the end of
/// the split. RA stays ready as data.
pub(super) fn hold_stwu_address(c: &mut Core, op: &Op, split_end: u64) {
    for &(r, _) in &op.dsts {
        if r != NO_REG {
            let held = split_end + k::PPU_SECTOR_CROSS_STWU_ADDRESS_CYCLES;
            c.addr_ready[r as usize] = c.addr_ready[r as usize].max(held);
        }
    }
}

/// The cycle from which `barrier`, issued at `t`, holds the instructions
/// after it.
///
/// A `sync` holds them from the latest of:
/// - `t`;
/// - the cycle each read-and-claim machine of the L2 completes its last
///   task: the fetch of a line from memory for an older store, load or
///   touch, or an older `dcbf` of a line the L2 did not hold;
/// - the cycle the L2 store queue gives the L2 the request of the last
///   older store or `dcbf` ([`send_l2_request`]);
/// - the cycle each task of a runnable sibling thread on a read-and-claim
///   machine completes.
///
/// An `lwsync` or an `isync` holds them from the later of `t` and the
/// cycle the request of an older `dcbf` of a line the L2 did not hold
/// leaves the store queue ([`PPU_DCBF_MISS_QUEUE_CYCLES`]). It does not
/// wait for that `dcbf`'s read-and-claim machine.
///
/// [CBE-Handbook p:795 s:C.3.5] a `sync` or an `lwsync` at the bottom of
/// the store queue waits for the L2's `sync_done` signal.
///
/// The `ppu_issue_sync_sibling` capture shows the wait for the sibling's
/// tasks. Its timed thread does no load or store. In cycles an iteration:
/// - a `sync` and 256 `addi` take 3072 beside a sibling whose `dcbf` and
///   stores miss the L2, and 963 beside a sibling of `addi`;
/// - the 256 `addi` with no `sync` take 723 and 738 beside the same
///   siblings.
///
/// The model sees at most one task of each machine of the sibling, so
/// its `sync` waits less than the console's.
///
/// [CBE-Handbook p:144 s:6.1.5.7] a store that the L2 store queue gives
/// to a read-and-claim state machine is complete when that machine
/// completes it.
///
/// In the `ppu_issue_store_miss_barriers` capture, a store miss adds
/// about 325 cycles to a `sync` and none to an `lwsync`.
///
/// [`PPU_DCBF_MISS_QUEUE_CYCLES`]: k::PPU_DCBF_MISS_QUEUE_CYCLES
pub(super) fn barrier_start(tables: &Tables, t: u64, barrier: Barrier) -> u64 {
    match barrier {
        Barrier::Sync => t
            .max(tables.caches.ncu.store_done())
            .max(tables.rc_done())
            .max(tables.l2_request)
            .max(tables.sibling_rc_done()),
        Barrier::Lwsync | Barrier::Isync => t.max(tables.flush_queued),
    }
}

// The request of a `dcbf` leaves the store queue no later than its
// read-and-claim machine completes, which a `sync` waits for.
const _: () = assert!(k::PPU_DCBF_MISS_QUEUE_CYCLES <= k::PPU_DCBF_MISS_SYNC_CYCLES);

impl Tables {
    /// The latest cycle a read-and-claim machine of the L2 completes its
    /// last task, or 0.
    pub(super) fn rc_done(&self) -> u64 {
        self.rc_free
            .iter()
            .copied()
            .max()
            .unwrap_or(0)
            .max(self.spare_free)
    }

    /// The latest cycle a task of a runnable sibling thread on a
    /// read-and-claim machine completes, or 0.
    fn sibling_rc_done(&self) -> u64 {
        self.sibling_rc_free.iter().copied().max().unwrap_or(0)
    }
}

/// Gives the task on the line at real address `ra` to a read-and-claim
/// machine of the L2. The task takes `cycles`.
///
/// The task takes this thread's machine that is free first. It starts at
/// the latest of these cycles ([`rc_free_for`]). The tasks of a runnable
/// sibling thread keep machines busy too:
/// - `last`, the first cycle the instruction that sends it can send it:
///   the cycle the L2 takes the request of a store or a `dcbf`
///   ([`send_l2_request`]), the start of a load, or the request of a
///   touch;
/// - the cycle that machine is free;
/// - the cycle each other machine completes a task on a line of the same
///   L2 congruence class.
///
/// A load's fetch that starts while the two threads' touches keep more
/// machines busy than their limit ([`touches_past_limit`]) takes the
/// machine the limit leaves free instead. CellGov keeps that machine's
/// task apart from the six records (`spare_free`), so each touch still
/// running keeps its record.
///
/// So the seventh task of a run waits for the first, and so does a task
/// one L2 set stride after the one before it. The
/// `ppu_issue_store_miss_machines` console capture shows both waits for
/// store misses. A `sync` after the seventh and the thirteenth line of a
/// run takes one more fetch. After a pair in one class it takes one more
/// than after a pair in two. The `ppu_issue_store_hit_machines` capture
/// shows the same step at the seventh and the thirteenth `dcbf` of a line
/// the L2 does not hold. The `ppu_issue_flush_miss_machines` capture shows
/// two more waits of a store miss, with no `sync` between:
/// - it waits for the machine of such a `dcbf` before it, when the store's
///   line is in the `dcbf`'s congruence class;
/// - it waits for a free machine when the `dcbf` instructions hold all six.
///
/// [CBE-Handbook p:143 s:6.1.5.6] the L2 has six read-and-claim state machines, and two of them never work on one congruence class at once.
/// [CBE-Handbook p:140 s:6.1.5.1] the L2 has a real-address index.
///
/// It returns the cycle the task starts.
pub(super) fn claim_rc_machine(
    tables: &mut Tables,
    last: u64,
    ra: u64,
    cycles: u64,
    task: L2TaskKind,
) -> u64 {
    let start = last.max(rc_free_for(tables, last, ra, task));
    if task == L2TaskKind::Reload && touches_past_limit(tables, start) {
        tables.spare_free = start + cycles;
        tables.spare_class = l2_class(ra);
        return start;
    }
    let machines = tables
        .rc_free
        .iter_mut()
        .zip(&mut tables.classes)
        .zip(&mut tables.tasks);
    if let Some(((free, owner), kind)) = machines.min_by_key(|((free, _), _)| **free) {
        *free = start + cycles;
        *owner = l2_class(ra);
        *kind = task;
    }
    start
}

/// Whether this thread's own tasks keep every read-and-claim machine busy
/// at cycle `at`. The task of the spare machine (`spare_free`) counts as
/// one of them.
fn own_full(tables: &Tables, at: u64) -> bool {
    let busy = tables.rc_free.iter().filter(|&&free| free > at).count();
    busy + usize::from(tables.spare_free > at) >= k::PPU_L2_RC_MACHINES
}

/// Holds this thread's next cacheable store, `dcbf` or `dcbz` to `start`, the
/// cycle the task of a store or a `dcbf` starts, when `full`.
///
/// `full` tells whether this thread's own tasks kept every machine busy
/// at the cycle the task could first start. Then the request waits in
/// the L2 store queue for a free machine, and the requests behind it wait
/// too. So a thread that stores to missing lines and flushes with no
/// `sync` keeps no more tasks than the machines take, and runs at their
/// pace. A sibling's tasks hold no request here: the pressure gives them
/// at most one task's length each.
///
/// [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in,
/// first out, and gives each request to a read-and-claim machine.
fn hold_requests(tables: &mut Tables, full: bool, start: u64) {
    if full {
        tables.request_hold = tables.request_hold.max(start);
    }
}

/// Holds the L2 store queue until [`PPU_L2_MISS_REQUEST_CYCLES`] past
/// `start`, the cycle the task of a store miss starts, when `class` is
/// true.
///
/// `class` tells whether the task waited for this thread's fetch of a
/// line for a store in its line's L2 congruence class
/// ([`class_store_free`]). The request waits at the head of the queue for
/// that store, so the requests behind it wait too, and the next one goes
/// a request's length after it. A wait for a `dcbf` holds no request. In
/// the `ppu_issue_flush_miss_machines` capture, a `sync` between six
/// `dcbf` and six store misses to the same lines costs 260 cycles an
/// iteration. With a hold behind each `dcbf`, the issue model's cost
/// falls to 112.
///
/// No capture shows a longer hold. With any instruction between a
/// `sync` and the stores, a store miss behind such a wait adds:
/// - 26 to 52 cycles per iteration in the `ppu_issue_store_class_sep`
///   capture;
/// - 7 to 35 in the `ppu_issue_store_class_lockstep` capture. When the
///   wait is for the sibling's store, it adds 27 to 48, and that wait
///   holds no request here either.
///
/// The cost of a pair in a class right after its `dcbf` is the class's
/// own window ([`close_flushed_classes`]).
///
/// [`PPU_L2_MISS_REQUEST_CYCLES`]: k::PPU_L2_MISS_REQUEST_CYCLES
///
/// [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in,
/// first out. It sometimes does not dispatch until a read-and-claim
/// machine completes a previous store, because no two machines work on
/// one congruence class at once.
fn hold_queue(tables: &mut Tables, class: bool, start: u64) {
    if class {
        let resumes = start + k::PPU_L2_MISS_REQUEST_CYCLES;
        tables.l2_request_free = tables.l2_request_free.max(resumes);
    }
}

/// Notes a `dcbf` of the line at real address `ra` for the next `sync`
/// ([`close_flushed_classes`]). `modified` tells whether a store had
/// modified the line. A `dcbf` past the first [`SYNC_FLUSHES`] keeps no
/// entry, but still counts, so the `sync` knows which `dcbf` was last.
///
/// [`SYNC_FLUSHES`]: super::SYNC_FLUSHES
pub(super) fn note_sync_flush(tables: &mut Tables, ra: u64, modified: bool) {
    if let Some(slot) = tables.sync_flushes.get_mut(tables.sync_flush_count) {
        *slot = (l2_class(ra), modified);
    }
    tables.sync_flush_count = tables.sync_flush_count.saturating_add(1);
}

/// Closes each L2 congruence class that two `dcbf` of modified lines
/// since the last `sync` hit, for [`PPU_DCBF_CLASS_PAIR_BUSY_CYCLES`] past
/// `back`, the cycle this `sync` releases the instructions after it.
///
/// A store miss to the class that issues in that window waits for its end
/// ([`class_busy_until`]). When the class's second such `dcbf` is the
/// last `dcbf` before the `sync`, a store miss that issues within
/// [`PPU_DCBF_CLASS_PAIR_RACE_CYCLES`] of `back` takes the class first.
///
/// The documents name no such window. [CBE-Handbook p:143 s:6.1.5.6] a
/// castout machine can still work after its read-and-claim machine
/// finishes. In the `ppu_issue_store_class_sep` capture, a pair of store
/// misses in one class right after its flush runs 135 to 176 cycles an
/// iteration faster than with any instruction between. In the
/// `ppu_issue_store_class_race` capture it runs fast after a flush of A,
/// B, A' and slow after A, A', B. The `ppu_issue_store_class_flush_count`
/// capture shows the same behind six more `dcbf` of other classes, and the
/// `ppu_issue_store_class_barrier_kind` capture shows that an `lwsync`, an
/// `eieio` or no barrier in place of the `sync` closes no class.
///
/// [`PPU_DCBF_CLASS_PAIR_BUSY_CYCLES`]: k::PPU_DCBF_CLASS_PAIR_BUSY_CYCLES
/// [`PPU_DCBF_CLASS_PAIR_RACE_CYCLES`]: k::PPU_DCBF_CLASS_PAIR_RACE_CYCLES
pub(super) fn close_flushed_classes(tables: &mut Tables, back: u64) {
    let count = tables.sync_flush_count;
    let flushes = &tables.sync_flushes[..count.min(tables.sync_flushes.len())];
    for (i, &(class, modified)) in flushes.iter().enumerate() {
        // Each class once, at its second modified `dcbf`.
        let earlier = flushes[..i]
            .iter()
            .filter(|&&(c, m)| c == class && m)
            .count();
        if !modified || earlier != 1 {
            continue;
        }
        // A `dcbf` that kept no entry can still be the last one.
        let last = i + 1 == count;
        let from = if last {
            back + k::PPU_DCBF_CLASS_PAIR_RACE_CYCLES
        } else {
            back
        };
        let record = ClassBusy {
            class,
            from,
            until: back + k::PPU_DCBF_CLASS_PAIR_BUSY_CYCLES,
        };
        let slot = tables
            .class_busy
            .iter_mut()
            .min_by_key(|r| r.until)
            .expect("a const assertion keeps CLASS_BUSY_RECORDS above zero");
        *slot = record;
    }
    tables.sync_flush_count = 0;
}

/// The cycle the L2 congruence class of real address `ra` opens to a
/// store miss that issues at `issue`, or 0 when it is open
/// ([`close_flushed_classes`]).
///
/// A store miss that issues before the record's `from` takes the class,
/// and the record ends.
fn class_busy_until(tables: &mut Tables, ra: u64, issue: u64) -> u64 {
    let class = l2_class(ra);
    let Some(record) = tables
        .class_busy
        .iter_mut()
        .find(|r| r.until > issue && r.class == class)
    else {
        return 0;
    };
    if issue < record.from {
        record.until = 0;
        return 0;
    }
    record.until
}

/// The cycles `op`, ready at `t`, waits for an older request of this
/// thread that waits for a free read-and-claim machine ([`hold_requests`]).
///
/// A cacheable store, a `dcbf` and a `dcbz` send their requests through
/// the L2 store queue, so each waits. Any other op waits none.
///
/// [CBE-Handbook p:147 s:6.1.6.4] a `dcbz` is handled like a store and bypasses none of the store queues.
pub(super) fn request_wait(tables: &Tables, op: &Op, t: u64) -> u64 {
    let queued = matches!(
        op.kind,
        Kind::Store {
            inhibited: false,
            ..
        } | Kind::Flush { .. }
            | Kind::ZeroLine { .. }
    );
    if queued {
        tables.request_hold.saturating_sub(t)
    } else {
        0
    }
}

/// Gives the L2 the request of a store or a `dcbf` on the line at real
/// address `ra`, and returns the cycle the L2 takes it. The request is
/// ready at `ready`, and holds the L2 store queue for `cycles`.
///
/// The L2 store queue unloads one request at a time, first in, first
/// out. A request starts at the later of `ready` and the end of the
/// request before it, or of a hold behind a store that waited for its
/// congruence class ([`hold_queue`]). A request on the line of the
/// request before it goes with that request when it is ready before the
/// L2 takes it.
///
/// [CBE-Handbook p:144 s:6.1.5.7] the L2 store queue unloads first in, first out.
fn send_l2_request(tables: &mut Tables, ready: u64, ra: u64, cycles: u64) -> u64 {
    let line = ra / k::PPU_CACHE_LINE_BYTES;
    let last = tables.l2_request;
    if last != 0 && line == tables.l2_request_line && ready <= last {
        return last;
    }
    let at = ready.max(tables.l2_request_free);
    tables.l2_request = at;
    tables.l2_request_line = line;
    tables.l2_request_free = at + cycles;
    at
}

/// Queues the request of a `dcbf` at cycle `t` of the line at real
/// address `ra`, which the L2 does not hold.
pub(super) fn queue_flush_miss(tables: &mut Tables, t: u64, ra: u64) {
    let sent = send_l2_request(tables, t, ra, k::PPU_L2_REQUEST_CYCLES);
    let full = first_free(tables) > sent;
    let own = own_full(tables, sent);
    let wait = if full {
        k::PPU_DCBF_MISS_RC_FULL_CYCLES
    } else {
        0
    };
    let start = claim_rc_machine(
        tables,
        sent,
        ra,
        k::PPU_DCBF_MISS_SYNC_CYCLES + wait,
        L2TaskKind::Flush,
    );
    tables.flush_queued = tables.flush_queued.max(t + k::PPU_DCBF_MISS_QUEUE_CYCLES);
    hold_requests(tables, own, start);
}

/// The cycles a store miss whose fetch can start at `at` adds to its
/// fetch. `at` is the cycle the L2 takes the store's request, or the end
/// of each fetch for a load or a touch that started by then
/// ([`fetches_done`]), whichever is later:
/// - none while a read-and-claim machine is free at `at`;
/// - [`PPU_STORE_MISS_RC_FULL_CYCLES`] when every machine is busy;
/// - [`PPU_STORE_MISS_RC_FULL_STORE_CYCLES`] when every machine is busy
///   and the machine that is free first fetches a line for a store.
///
/// [`PPU_STORE_MISS_RC_FULL_CYCLES`]: k::PPU_STORE_MISS_RC_FULL_CYCLES
/// [`PPU_STORE_MISS_RC_FULL_STORE_CYCLES`]: k::PPU_STORE_MISS_RC_FULL_STORE_CYCLES
fn store_miss_wait(tables: &Tables, at: u64) -> u64 {
    match full_behind(tables, at) {
        None => 0,
        Some(L2TaskKind::Store) => k::PPU_STORE_MISS_RC_FULL_STORE_CYCLES,
        Some(_) => k::PPU_STORE_MISS_RC_FULL_CYCLES,
    }
}

/// The kind of task of this thread's machine free first when every
/// read-and-claim machine of the L2 is busy at `at`, or `None` while one
/// is free.
///
/// The siblings' tasks keep machines busy ([`first_free`]). The kind is
/// always that of a machine of this thread, even when a sibling's tasks
/// fill the L2 and that machine is free already. No capture times a wait
/// behind a sibling's task by the task's kind.
fn full_behind(tables: &Tables, at: u64) -> Option<L2TaskKind> {
    if first_free(tables) <= at {
        return None;
    }
    let first = tables.rc_free.iter().zip(&tables.tasks);
    first.min_by_key(|(free, _)| **free).map(|(_, &task)| task)
}

/// The later of `at` and the cycle each fetch of a kind in `kinds` that
/// started by `at` completes.
///
/// A fetch of a line from memory for a store waits for each fetch for a
/// load or a touch that started before it, and the other way round. A
/// fetch that waits for a machine past `at` holds no fetch of the other
/// kind. CellGov takes the last [`PPU_STORE_MISS_FETCH_CYCLES`] of a task
/// as its fetch.
///
/// The documents give no such wait. In the `ppu_issue_load_miss_machines`
/// capture, cycles an iteration:
/// - a store miss alone takes 1778, and after one load or touch miss of
///   another line about 2170;
/// - 6 load misses take 1759, and 6 then a store miss 2086;
/// - 8 load misses take 2046, and 8 then a store miss 2050;
/// - a load miss alone takes 1762, and after 5 store misses 1987.
///
/// [`PPU_STORE_MISS_FETCH_CYCLES`]: k::PPU_STORE_MISS_FETCH_CYCLES
fn fetches_done(tables: &Tables, at: u64, kinds: &[L2TaskKind]) -> u64 {
    let spare = (&tables.spare_free, &L2TaskKind::Reload);
    tables
        .rc_free
        .iter()
        .zip(&tables.tasks)
        .chain([spare])
        .filter(|&(&free, task)| {
            kinds.contains(task) && free.saturating_sub(k::PPU_STORE_MISS_FETCH_CYCLES) <= at
        })
        .map(|(&free, _)| free)
        .fold(at, u64::max)
}

/// The first cycle the fetch of the line at real address `ra` for a task
/// of kind `task` at cycle `t` can start. `task` is a load's or a touch's
/// fetch. The fetch starts once both hold:
/// - a read-and-claim machine can take it ([`rc_free_for`]);
/// - each fetch for a store that started by then completes
///   ([`fetches_done`]).
///
/// When every machine is busy for the fetch at `t` and the machine free
/// first fetches a line for a store, the fetch starts
/// [`PPU_LOAD_MISS_RC_FULL_STORE_CYCLES`] later still.
///
/// [`PPU_LOAD_MISS_RC_FULL_STORE_CYCLES`]: k::PPU_LOAD_MISS_RC_FULL_STORE_CYCLES
pub(super) fn reload_free_for(tables: &Tables, t: u64, ra: u64, task: L2TaskKind) -> u64 {
    let start = fetches_done(
        tables,
        t.max(rc_free_for(tables, t, ra, task)),
        &[L2TaskKind::Store],
    );
    let full = first_free_for(tables, t, task) > t;
    if full && full_behind(tables, t) == Some(L2TaskKind::Store) {
        start + k::PPU_LOAD_MISS_RC_FULL_STORE_CYCLES
    } else {
        start
    }
}

/// The first cycle a read-and-claim machine of the L2 is free for a task
/// of kind `task` at cycle `at`.
///
/// A load's fetch while the touches keep more machines busy than their
/// limit ([`touches_past_limit`]) waits for the machine the
/// limit leaves free (`spare_free`), or for the first free machine
/// ([`first_free`]) when that comes sooner. Every other task waits for
/// the first free machine.
fn first_free_for(tables: &Tables, at: u64, task: L2TaskKind) -> u64 {
    if task == L2TaskKind::Reload && touches_past_limit(tables, at) {
        tables.spare_free.min(first_free(tables))
    } else {
        first_free(tables)
    }
}

/// Whether the touches of this thread and of a runnable sibling thread
/// together keep more than [`PPU_TOUCH_RC_MACHINES`] read-and-claim
/// machines busy at cycle `at`.
///
/// [CBE-Handbook p:143 s:6.1.5.6] The CIU_ModeSetup register limits the read-and-claim machines that prefetches use.
///
/// CellGov still lets the touches take all six machines, because their
/// own timing fits the `ppu_issue_touch_run_loads` and
/// `ppu_issue_touch_flush` captures only that way. In the
/// `ppu_issue_touch_miss_wait` capture, a load from memory after eight
/// touches of memory lines waits for no machine.
///
/// The limit is one setting of the L2, and
/// [CBE-Handbook p:131 s:6.1] the two threads share the L2. In the
/// `ppu_issue_touch_sibling_limit` capture, a load from memory with no
/// touch before it takes about 100 cycles a pass more beside a sibling
/// that touches memory lines than beside a sibling of `addi`. That is
/// less than one task of a machine, so the sibling's touches leave the
/// load a free machine.
///
/// [`PPU_TOUCH_RC_MACHINES`]: k::PPU_TOUCH_RC_MACHINES
fn touches_past_limit(tables: &Tables, at: u64) -> bool {
    let own = tables.rc_free.iter().zip(&tables.tasks);
    let sibling = tables.sibling_rc_free.iter().zip(&tables.sibling_kinds);
    let touches = own
        .chain(sibling)
        .filter(|&(&free, &kind)| kind == L2TaskKind::Touch && free > at)
        .count();
    touches > k::PPU_TOUCH_RC_MACHINES
}

/// The L2 congruence class of real address `ra`.
fn l2_class(ra: u64) -> u64 {
    (ra / k::PPU_CACHE_LINE_BYTES) % k::PPU_L2_SETS as u64
}

/// The first cycle a read-and-claim machine of the L2 can start a task of
/// kind `task` at cycle `at` on the line at real address `ra`. It is the
/// later of these:
/// - the cycle a machine is free for the task ([`first_free_for`]);
/// - the cycle each machine completes a task on a line of the same
///   congruence class.
///
/// [`claim_rc_machine`] starts the task no earlier. The machines count the
/// tasks of this thread and the tasks of a runnable sibling together.
pub(super) fn rc_free_for(tables: &Tables, at: u64, ra: u64, task: L2TaskKind) -> u64 {
    let class = l2_class(ra);
    let own = tables.rc_free.iter().zip(&tables.classes);
    let spare = (&tables.spare_free, &tables.spare_class);
    let sibling = tables.sibling_rc_free.iter().zip(&tables.sibling_classes);
    let same_class = own
        .chain([spare])
        .chain(sibling)
        .filter(|&(_, &owner)| owner == class)
        .map(|(&free, _)| free)
        .max()
        .unwrap_or(0);
    first_free_for(tables, at, task).max(same_class)
}

/// The cycle each read-and-claim machine of the L2 completes its last
/// task of this thread on a store to a line of the congruence class of
/// real address `ra`, or 0.
///
/// A sibling's stores count none ([`hold_queue`]).
fn class_store_free(tables: &Tables, ra: u64) -> u64 {
    let class = l2_class(ra);
    let own = tables
        .rc_free
        .iter()
        .zip(&tables.classes)
        .zip(&tables.tasks);
    own.filter(|&((_, &owner), &task)| owner == class && task == L2TaskKind::Store)
        .map(|((&free, _), _)| free)
        .max()
        .unwrap_or(0)
}

/// The first cycle a read-and-claim machine of the L2 is free.
///
/// The two threads' tasks together keep no more than the L2's machines
/// busy. So the first machine is free when the shortest of the
/// [`PPU_L2_RC_MACHINES`] longest tasks of the two threads completes.
///
/// The task of the spare machine (`spare_free`) counts as one more task
/// on the same machines. So once the touches fall back to their limit, a
/// new task waits until no more than five of this thread's tasks run.
///
/// [`PPU_L2_RC_MACHINES`]: k::PPU_L2_RC_MACHINES
fn first_free(tables: &Tables) -> u64 {
    const N: usize = k::PPU_L2_RC_MACHINES;
    let mut own = [0; N + 1];
    own[..N].copy_from_slice(&tables.rc_free);
    own[N] = tables.spare_free;
    own.sort_unstable();
    // With no sibling task past this thread's first free machine, that
    // machine is the first free one.
    if tables.sibling_rc_free.iter().all(|&free| free <= own[1]) {
        return own[1];
    }
    let mut all = [0; 2 * N + 1];
    all[..=N].copy_from_slice(&own);
    all[N + 1..].copy_from_slice(&tables.sibling_rc_free);
    all.sort_unstable();
    all[N + 1]
}

/// The 16-byte block that holds `ea`.
fn block_of(ea: u64) -> u64 {
    ea / k::PPU_STORE_ENTRY_BYTES
}

/// The bytes of block `block` in `[ea, end)`, bit `i` for byte `i`.
pub(super) fn bytes_in(block: u64, ea: u64, end: u64) -> u16 {
    let base = block.wrapping_mul(k::PPU_STORE_ENTRY_BYTES);
    let lo = ea.max(base) - base;
    let hi = end
        .min(base.saturating_add(k::PPU_STORE_ENTRY_BYTES))
        .saturating_sub(base);
    if lo >= hi {
        return 0;
    }
    ((1u32 << hi) - (1u32 << lo)) as u16
}

/// A store's parts as (address, bytes), one per 16-byte block it writes.
///
/// [PPC-Book1 p:49 s:3.3.6] an `stswx` with a byte count of zero stores
/// no bytes, so it has no part.
fn store_parts(ea: u64, len: u8) -> impl Iterator<Item = (u64, u8)> {
    let bytes = u64::from(len);
    let mut at = 0;
    std::iter::from_fn(move || {
        if at >= bytes {
            return None;
        }
        let here = ea.wrapping_add(at);
        let room = k::PPU_STORE_ENTRY_BYTES - here % k::PPU_STORE_ENTRY_BYTES;
        let part = (bytes - at).min(room);
        at += part;
        Some((here, part as u8))
    })
}

/// Whether a store's first part at `ea` gathers into the youngest entry.
///
/// It does when that entry holds bytes of the same 16-byte block. In the
/// `ppu_issue_store_queue_drain` capture, 32 `std` two to a block take 90
/// cycles an iteration, and 32 `std` one to a block take 253.
fn gathers(tables: &Tables, ea: u64) -> bool {
    let youngest = &tables.stores[(tables.next_store + PENDING_ENTRIES - 1) % PENDING_ENTRIES];
    youngest.mask != 0 && youngest.block == block_of(ea)
}

/// The new entries a store takes: one per 16-byte block, less one that gathers.
fn new_entries(tables: &Tables, ea: u64, len: u8) -> usize {
    let parts = store_parts(ea, len).count();
    parts.saturating_sub(usize::from(parts != 0 && gathers(tables, ea)))
}

/// The earliest cycle from `t` at which a store has room for its new entries.
///
/// The store waits:
/// - while the store queue is full, until the oldest entries leave it;
/// - while the pending entries are full, until the oldest entry writes
///   its bytes into the cache.
///
/// No entry is lost. In the `ppu_issue_store_queue_full` capture, 16
/// `std` and a load of the first one's bytes take 49 cycles an iteration.
/// With 17 `std` they take 52, so the load still waits for its store.
///
/// [CBE-Handbook p:762 s:A.7.4] a load that hits the store queue waits
/// until the store has written its data into the cache.
pub(super) fn queue_room(tables: &Tables, t: u64, ea: u64, len: u8) -> u64 {
    let new = new_entries(tables, ea, len);
    let slot = (0..new.min(k::PPU_STORE_QUEUE_ENTRIES))
        .map(|i| tables.slots[(tables.next_slot + i) % k::PPU_STORE_QUEUE_ENTRIES])
        .max()
        .unwrap_or(0);
    let written = (0..new.min(PENDING_ENTRIES))
        .map(|i| &tables.stores[(tables.next_store + i) % PENDING_ENTRIES])
        .filter(|s| s.mask != 0)
        .map(|s| s.done)
        .max()
        .unwrap_or(0);
    t.max(slot).max(written)
}

/// Puts a store of the bytes of `operand` into the store queue.
///
/// The caches store the line of each byte at that byte's real address,
/// which the tail gives for the bytes on the next page. The store queue's
/// entries take their blocks from the real address of the first byte
/// alone.
///
/// The store takes one entry per 16-byte block. Its first part gathers
/// into the youngest entry when that entry holds the same block.
///
/// An entry keeps the bytes its stores wrote, so a load waits only for
/// the bytes it reads. When a store gathers into an entry that wrote its
/// bytes into the cache, the entry drops those bytes. In the
/// `ppu_issue_store_gather_hit` capture, an `stw`, 96 `addi`, an `stw` to
/// the same block and a load of the first word take 100 cycles an
/// iteration. With the second `stw` to another line they take 103.
///
/// Each entry takes a slot of the store queue until it leaves, and
/// pends until it writes its bytes into the cache. The entries of one
/// store leave [`PPU_STORE_SLOT_DRAIN_CYCLES`] apart and write
/// [`PPU_STORE_DRAIN_CYCLES`] apart.
///
/// [`PPU_STORE_SLOT_DRAIN_CYCLES`]: k::PPU_STORE_SLOT_DRAIN_CYCLES
/// [`PPU_STORE_DRAIN_CYCLES`]: k::PPU_STORE_DRAIN_CYCLES
///
/// The store's request is ready at its last cycle from `t`, and the L2
/// takes it no earlier than the end of the request before it
/// ([`send_l2_request`]). The request holds the L2 store queue for
/// [`PPU_L2_MISS_REQUEST_CYCLES`] when the store misses the L2, and for
/// [`PPU_L2_REQUEST_CYCLES`] when it does not.
///
/// [`PPU_L2_MISS_REQUEST_CYCLES`]: k::PPU_L2_MISS_REQUEST_CYCLES
/// [`PPU_L2_REQUEST_CYCLES`]: k::PPU_L2_REQUEST_CYCLES
///
/// A store to a line the L2 does not hold completes when the L2 has that
/// line from memory, [`PPU_STORE_MISS_FETCH_CYCLES`] after the cycle the
/// L2 takes the store's request or after a read-and-claim machine is free
/// and no machine works on the line's L2 congruence class, whichever is
/// later. The fetch also waits for each fetch for a load or a touch that
/// started by the cycle the L2 takes the store's request
/// ([`fetches_done`]). An older load's fetch that waits for a machine
/// past that cycle holds no store.
/// A store that crosses into a second line the L2 does not hold takes a
/// second machine, in that line's class. In the
/// `ppu_issue_store_cross_machines` capture, a `sync` after 4 such stores
/// waits a round more than after 3, as after 8 store misses of one line
/// each. The entries keep their drain times. The request
/// takes its data to the L2, so it is ready from `t` as the entries are.
/// When every read-and-claim machine is busy at the cycle the fetch can
/// start, after those load and touch fetches, the fetch takes more
/// ([`store_miss_wait`]), and the thread's next store or `dcbf` waits for
/// the fetch to start ([`hold_requests`]). When the fetch waits for this
/// thread's fetch for a store in its line's congruence class, the L2
/// store queue holds the requests behind it ([`hold_queue`]). A wait for
/// a `dcbf` holds no request, and a wait for a sibling's store holds none
/// either. [CBE-Handbook p:131 s:6.1] The two threads share the L2 store
/// queue, but in the `ppu_issue_store_class_lockstep` capture a store
/// miss behind a wait for the sibling's store adds no hold. The fetch
/// also waits while a `sync` keeps the line's class closed after two
/// `dcbf` of modified lines in it ([`close_flushed_classes`]).
///
/// [`PPU_STORE_MISS_FETCH_CYCLES`]: k::PPU_STORE_MISS_FETCH_CYCLES
///
/// [CBE-Handbook p:144 s:6.1.5.7] A CIU store queue request goes to the L2 as its address and then its data, and the L2 store queue gives it to a read-and-claim machine.
///
/// When `inhibited` is true, the store changes no cache tag and fetches
/// no line. It holds the next caching-inhibited load ([`Ncu::store`]).
/// A `sync` waits for the store's own EIB operation, but the documents
/// do not give its time. In the `ppu_issue_inhibited_store_done`
/// capture, a store of RSX local memory adds 146 cycles to a `sync` after
/// it, which the `sync` waits for ([`Ncu::store_done`]).
///
/// [`Ncu::store`]: crate::timing::ncu::Ncu::store
/// [`Ncu::store_done`]: crate::timing::ncu::Ncu::store_done
///
/// [CBE-Handbook p:134 s:6.1.2.2] The CIU sends an access to the NCU or to the L2 by the page's I bit.
/// [CBE-Handbook p:208 s:8.4.1.1] A caching-inhibited store is an EIB operation of the instruction's own length, and only a cacheable L2 miss reads a 128-byte line.
/// [CBE-Handbook p:795 s:C.3.5] A `sync` at the bottom of the store queue waits for the BIU's `st_done` signal.
///
/// The store changes the cache tags at its issue cycle `issue`. Its
/// entries take their cycles from `t`, the cycle the VSU issue queue lets
/// the op go.
///
/// [CBE-Handbook p:756 s:A.6.2] Figure A-3 sends the LSU part of a VXU or FPU store from IU issue, beside the VSU issue queue.
#[inline]
pub(super) fn queue_store(
    tables: &mut Tables,
    issue: u64,
    t: u64,
    op: &Op,
    operand: Operand,
    inhibited: bool,
) {
    if inhibited {
        tables.caches.ncu.store(issue);
    } else {
        let last = t + u64::from(op.span.saturating_sub(1));
        let misses = tables.caches.store_misses(issue, operand);
        let cycles = if misses.iter().any(Option::is_some) {
            k::PPU_L2_MISS_REQUEST_CYCLES
        } else {
            k::PPU_L2_REQUEST_CYCLES
        };
        let sent = send_l2_request(tables, last, operand.ra, cycles);
        let start = fetches_done(tables, sent, &[L2TaskKind::Reload, L2TaskKind::Touch]);
        for ra in misses.into_iter().flatten() {
            let start = start.max(class_busy_until(tables, ra, issue));
            let own = own_full(tables, start);
            let class = class_store_free(tables, ra) > start;
            let cycles = k::PPU_STORE_MISS_FETCH_CYCLES + store_miss_wait(tables, start);
            let began = claim_rc_machine(tables, start, ra, cycles, L2TaskKind::Store);
            hold_requests(tables, own, began);
            hold_queue(tables, class, began);
        }
    }
    let Operand { ra, len, .. } = operand;
    // [CBE-Handbook p:134 s:6.1.2.2] the CIU store queue holds
    // 16-byte entries. [CBE-Handbook p:144 s:6.1.5.7] the L2
    // store queue that takes each CIU request unloads first in,
    // first out. The interval between two entries of one store
    // is fitted to the `ppu_issue_multiple` capture. Each store
    // starts its own chain: in the `ppu_issue_load_hit_store`
    // capture, a store to the loaded line after three stores to
    // other lines takes as long as that store alone.
    let first = t + u64::from(op.span.saturating_sub(1)) + k::PPU_LOAD_HIT_STORE_CYCLES;
    let (mut done, mut leaves) = (first, first);
    let gather = gathers(tables, ra);
    let slots = k::PPU_STORE_QUEUE_ENTRIES;
    for (index, (at, part)) in store_parts(ra, len).enumerate() {
        let block = block_of(at);
        let mask = bytes_in(block, at, at.saturating_add(u64::from(part)));
        if index == 0 && gather {
            let youngest =
                &mut tables.stores[(tables.next_store + PENDING_ENTRIES - 1) % PENDING_ENTRIES];
            if youngest.done <= t {
                youngest.mask = 0;
            }
            youngest.mask |= mask;
            youngest.done = youngest.done.max(done);
            let slot = &mut tables.slots[(tables.next_slot + slots - 1) % slots];
            *slot = (*slot).max(leaves);
        } else {
            let entry = &mut tables.stores[tables.next_store];
            debug_assert!(
                entry.mask == 0 || entry.done <= t,
                "a store overwrites an entry that has not written its bytes"
            );
            *entry = Queued { block, mask, done };
            tables.next_store = (tables.next_store + 1) % PENDING_ENTRIES;
            debug_assert!(
                tables.slots[tables.next_slot] <= t,
                "a store takes a slot of the store queue that is not free"
            );
            tables.slots[tables.next_slot] = leaves;
            tables.next_slot = (tables.next_slot + 1) % slots;
        }
        done += k::PPU_STORE_DRAIN_CYCLES;
        leaves += k::PPU_STORE_SLOT_DRAIN_CYCLES;
    }
}
