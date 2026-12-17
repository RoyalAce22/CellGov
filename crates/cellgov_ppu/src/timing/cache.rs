//! Tag-only models of the PPE's L1 data cache and L2 cache.
//!
//! [CBE-Handbook p:137 s:6.1.3.8] the L1 data cache replaces by a
//! 4-way pseudo-LRU policy, updated whenever a line is read; it never
//! casts out data, because it writes through.
//!
//! [CBE-Handbook p:139 s:6.1.5] the L2 is inclusive of the L1 data
//! cache, write-back, and allocates on a store miss.

use super::erat::{Context, DataErat, Invalidation};
use super::ncu::Ncu;
use super::op::Tail;
use cellgov_event::UnitId;
use cellgov_exec::DeratClass;
use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;

#[cfg(test)]
#[path = "tests/cancelled_touch_tests.rs"]
mod cancelled_touch_tests;
#[cfg(test)]
#[path = "tests/erat_users_tests.rs"]
mod erat_users_tests;
#[cfg(test)]
#[path = "tests/erat_warm_tests.rs"]
mod erat_warm_tests;
#[cfg(test)]
#[path = "tests/machine_wait_tests.rs"]
mod machine_wait_tests;
#[cfg(test)]
#[path = "tests/reload_drop_tests.rs"]
mod reload_drop_tests;
#[cfg(test)]
#[path = "tests/reload_queue_tests.rs"]
mod reload_queue_tests;
#[cfg(test)]
#[path = "tests/reload_write_tests.rs"]
mod reload_write_tests;
#[cfg(test)]
#[path = "tests/store_miss_tests.rs"]
mod store_miss_tests;
#[cfg(test)]
#[path = "tests/stretch_touches_tests.rs"]
mod stretch_touches_tests;
#[cfg(test)]
#[path = "tests/touch_full_queue_tests.rs"]
mod touch_full_queue_tests;
#[cfg(test)]
#[path = "tests/touch_queue_tests.rs"]
mod touch_queue_tests;

/// Where a load found its line. A later variant is farther from the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    L1,
    L2,
    Memory,
}

/// What a touch did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Touched {
    /// The cycle the touch took its request. A later load waits for it
    /// ([`Caches::touch_wait`]).
    pub(crate) accepted: u64,
    /// The cycle the thread waits for. A touch that finds the touch queue
    /// free waits for its own cycle. [`Caches::touch_after`] gives the
    /// hold of a touch that finds it full.
    pub(crate) held: u64,
    /// The cycle the touch sent its request for a line from memory, or
    /// `None` when it fetched no line from memory.
    pub(crate) fetch: Option<u64>,
}

/// The `len` bytes a load or store reaches from effective address `ea`
/// and real address `ra`.
///
/// When `tail` is `Some`, the bytes from its offset on are at its real
/// address. Their effective addresses follow `ea` without a gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Operand {
    pub(crate) ea: u64,
    pub(crate) ra: u64,
    pub(crate) len: u8,
    pub(crate) tail: Option<Tail>,
}

#[cfg(test)]
impl Operand {
    /// The `len` bytes at `ea` on a thread that does not translate.
    pub(crate) const fn untranslated(ea: u64, len: u8) -> Self {
        Self {
            ea,
            ra: ea,
            len,
            tail: None,
        }
    }
}

/// One line an access reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Line {
    /// The line number of the effective address, which picks the L1 set.
    index: u64,
    /// The line number of the real address, which tags the line in both
    /// caches and picks its L2 set.
    real: u64,
}

impl Line {
    fn of(ea: u64, ra: u64) -> Self {
        Self {
            index: ea / k::PPU_CACHE_LINE_BYTES,
            real: ra / k::PPU_CACHE_LINE_BYTES,
        }
    }

    /// The real address of the line's first byte.
    pub(crate) fn address(self) -> u64 {
        self.real * k::PPU_CACHE_LINE_BYTES
    }
}

/// A set-associative tag array with tree pseudo-LRU replacement.
///
/// [CBE-Handbook p:135 s:6.1] the L1 data cache has an effective-addressed
/// index and real-addressed tags, so two distinct lines never share a tag.
/// Each way keeps its whole line number for this reason.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Tags<const SETS: usize, const WAYS: usize> {
    /// Each way's line number. Only a way that `valid` marks holds a line.
    lines: [[u64; WAYS]; SETS],
    /// Each set's ways that hold a line, bit `w` for way `w`.
    valid: [u8; SETS],
    /// Each set's tree: bit `n - 1` is node `n` of a heap-ordered tree,
    /// and points to the half that holds the next victim.
    tree: [u8; SETS],
    /// Whether each way holds data newer than memory.
    modified: [[bool; WAYS]; SETS],
}

impl<const SETS: usize, const WAYS: usize> Tags<SETS, WAYS> {
    const LEVELS: u32 = WAYS.trailing_zeros();

    fn new() -> Self {
        const {
            assert!(
                WAYS <= u8::BITS as usize,
                "a set's valid byte marks each way"
            )
        };
        Self {
            lines: [[0; WAYS]; SETS],
            valid: [0; SETS],
            tree: [0; SETS],
            modified: [[false; WAYS]; SETS],
        }
    }

    fn set_of(line: u64) -> usize {
        (line % SETS as u64) as usize
    }

    fn holds(&self, set: usize, way: usize) -> bool {
        self.valid[set] >> way & 1 != 0
    }

    fn way_of(&self, set: usize, line: u64) -> Option<usize> {
        (0..WAYS).find(|&w| self.holds(set, w) && self.lines[set][w] == line)
    }

    fn find(&self, line: u64) -> Option<(usize, usize)> {
        let set = Self::set_of(line);
        self.way_of(set, line).map(|w| (set, w))
    }

    /// Point the set's tree away from `way`.
    fn touch(&mut self, set: usize, way: usize) {
        let mut node = 1usize;
        for level in (0..Self::LEVELS).rev() {
            let side = (way >> level) & 1;
            let bit = 1u8 << (node - 1);
            if side == 0 {
                self.tree[set] |= bit;
            } else {
                self.tree[set] &= !bit;
            }
            node = 2 * node + side;
        }
    }

    fn victim(&self, set: usize) -> usize {
        let mut node = 1usize;
        let mut way = 0usize;
        for _ in 0..Self::LEVELS {
            let side = usize::from(self.tree[set] >> (node - 1) & 1);
            way = 2 * way + side;
            node = 2 * node + side;
        }
        way
    }

    /// Whether `set` holds `line`; a hit updates the tree.
    fn lookup_in(&mut self, set: usize, line: u64) -> bool {
        match self.way_of(set, line) {
            Some(way) => {
                self.touch(set, way);
                true
            }
            None => false,
        }
    }

    /// Whether `line` is present; a hit updates the tree.
    fn lookup(&mut self, line: u64) -> bool {
        self.lookup_in(Self::set_of(line), line)
    }

    /// Place `line` in `set`, and return the line it evicted.
    fn fill_in(&mut self, set: usize, line: u64) -> Option<u64> {
        let empty = (!self.valid[set]).trailing_zeros() as usize;
        let way = if empty < WAYS {
            empty
        } else {
            self.victim(set)
        };
        self.fill_way(set, way, line)
    }

    /// Place `line` in way `way` of `set`, and return the line it evicted.
    fn fill_way(&mut self, set: usize, way: usize, line: u64) -> Option<u64> {
        let old = self.holds(set, way).then_some(self.lines[set][way]);
        self.lines[set][way] = line;
        self.valid[set] |= 1 << way;
        self.modified[set][way] = false;
        self.touch(set, way);
        old
    }

    /// Place `line`, and return the line it evicted.
    fn fill(&mut self, line: u64) -> Option<u64> {
        self.fill_in(Self::set_of(line), line)
    }

    fn drop_way(&mut self, set: usize, way: usize) {
        self.valid[set] &= !(1 << way);
        self.modified[set][way] = false;
    }

    fn invalidate(&mut self, line: u64) {
        if let Some((set, way)) = self.find(line) {
            self.drop_way(set, way);
        }
    }

    /// Mark `line` as newer than memory, when present.
    fn modify(&mut self, line: u64) {
        if let Some((set, way)) = self.find(line) {
            self.modified[set][way] = true;
        }
    }

    /// Clears the modified mark of `line` and returns whether it was set.
    fn write_back(&mut self, line: u64) -> bool {
        match self.find(line) {
            Some((set, way)) => std::mem::take(&mut self.modified[set][way]),
            None => false,
        }
    }

    fn is_modified(&self, line: u64) -> bool {
        self.find(line)
            .is_some_and(|(set, way)| self.modified[set][way])
    }
}

/// The lines of a small page.
const PAGE_LINES: usize = (1 << SMALL_PAGE_LOG2) / k::PPU_CACHE_LINE_BYTES as usize;

/// The L1 data cache: the effective line picks the set, and the real line
/// is the tag.
///
/// [CBE-Handbook p:137 s:6.1.3.9] The L1 data cache is indexed with effective addresses.
///
/// An effective address and its real address agree in the offset of a
/// small page. So a real line can sit only in the sets that agree with
/// it in the line bits of that offset: two of the 64 sets. The L1 holds
/// at most one copy of a real line.
///
/// [CBE-Handbook p:137 s:6.1.3.10] Data that two effective addresses alias can be in any of four ways at each of two congruence classes.
///
/// A reload writes its line when its data returns. Until then, the line
/// counts as present.
///
/// [CBE-Handbook p:137 s:6.1.3.7] The DCache tag array is updated after the reload is written to the DCache.
///
/// The documents do not say whether the PPE picks the way a reload
/// takes at the miss or at the return. A reload takes its way when it
/// queues, and the tree then points away from that way. A hit on the
/// line in that way before the reload returns does not keep the line.
/// In the `ppu_issue_victim_choice` capture, a load after a touch reload
/// returns misses only the line the touch chose, with or without a hit
/// on a line of the set before the return.
///
/// The line that the way holds leaves the L1 at a different cycle for
/// each kind of reload:
/// - a load's reload drops the line when the reload queues;
/// - a touch's reload drops the line when the reload writes.
///
/// In the `ppu_issue_set_retention` capture, a chain of loads of 4 lines
/// of a set misses about 5 times a pass after a load of a fifth line,
/// and about 2 times a pass after a touch of a fifth line. 4 loads that
/// do not wait for each other miss in turn after a pass that brings a
/// fifth line. Each miss drops the next line that the pass loads.
///
/// In the `ppu_issue_touch_reload` capture, 8 touches visit the same 8
/// lines of one L1 set on each pass. Their checks of the L1 come before
/// their reloads return, so 3 of the 8 lines stay from the pass before.
/// The console takes 643 cycles a load, about what 5 touch reloads cost.
#[derive(Debug, Clone, PartialEq, Eq)]
struct L1 {
    tags: Tags<{ k::PPU_L1D_SETS }, { k::PPU_L1D_WAYS }>,
    /// The queued reloads, oldest first. A reload leaves the table when it
    /// writes its line.
    ///
    /// [CBE-Handbook p:135 s:6.1] The L1 data cache has an 8-entry load-miss queue that the two threads share.
    ///
    /// The documents give no limit for touch reloads, and a touch reload
    /// takes an entry here. The PPE's limit for the two together is not
    /// known. CellGov uses 64, the touches that [`LINE_CYCLES`] keeps.
    reloads: [Reload; LINE_CYCLES],
    /// How many entries of `reloads` are in use.
    pending: usize,
}

/// A reload on its way to the L1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Reload {
    line: Line,
    /// The cycle the reload writes its line.
    at: u64,
    /// The way of its set that the reload writes.
    way: usize,
    /// The touches that wait for this reload: 0 for a load's reload, and
    /// 1 for a touch's reload, plus 1 for each later touch of its line.
    touches: usize,
    /// Whether the line comes from memory, and not from the L2.
    from_memory: bool,
}

impl Reload {
    const EMPTY: Self = Self {
        line: Line { index: 0, real: 0 },
        at: 0,
        way: 0,
        touches: 0,
        from_memory: false,
    };
}

impl L1 {
    fn new() -> Self {
        const {
            assert!(
                k::PPU_L1D_SETS.is_multiple_of(PAGE_LINES),
                "a page offset's line bits pick the low bits of a set"
            )
        };
        Self {
            tags: Tags::new(),
            reloads: [Reload::EMPTY; LINE_CYCLES],
            pending: 0,
        }
    }

    /// The set that the effective line of `line` picks.
    fn set_of(line: Line) -> usize {
        (line.index % k::PPU_L1D_SETS as u64) as usize
    }

    /// The set and the way that hold real line `real`, in any set that
    /// can hold it.
    fn find(&self, real: u64) -> Option<(usize, usize)> {
        let low = (real % PAGE_LINES as u64) as usize;
        (low..k::PPU_L1D_SETS)
            .step_by(PAGE_LINES)
            .find_map(|set| self.tags.way_of(set, real).map(|way| (set, way)))
    }

    /// Writes each reload that returns by cycle `t`. An earlier return
    /// writes first, and the older of two reloads that return together
    /// writes first.
    fn settle(&mut self, t: u64) {
        while let Some(i) = self.first_back(t) {
            let r = self.take(i);
            self.write_reload(r);
        }
    }

    /// The index of the reload that returns first by cycle `t`.
    fn first_back(&self, t: u64) -> Option<usize> {
        self.reloads[..self.pending]
            .iter()
            .enumerate()
            .filter(|(_, r)| r.at <= t)
            .min_by_key(|(_, r)| r.at)
            .map(|(i, _)| i)
    }

    /// Removes reload `i` and keeps the others in age order.
    fn take(&mut self, i: usize) -> Reload {
        let r = self.reloads[i];
        self.reloads.copy_within(i + 1..self.pending, i);
        self.pending -= 1;
        r
    }

    /// Whether a reload brings `line`'s real line to the set of its
    /// effective line.
    fn reloading(&self, line: Line) -> bool {
        self.reload_of(line).is_some()
    }

    /// Whether the set of `line`'s effective line holds its real line at
    /// cycle `t`, or a reload brings it there. A hit in the set updates
    /// the tree. A copy in another set is no hit.
    fn lookup(&mut self, t: u64, line: Line) -> bool {
        self.settle(t);
        self.tags.lookup_in(Self::set_of(line), line.real) || self.reloading(line)
    }

    /// The reload that brings `line`'s real line to the set of its
    /// effective line, as an index into `reloads`.
    fn reload_of(&self, line: Line) -> Option<usize> {
        let set = Self::set_of(line);
        self.reloads[..self.pending]
            .iter()
            .position(|r| r.line.real == line.real && Self::set_of(r.line) == set)
    }

    /// Records a touch of `line` that sends no request because its set
    /// holds the line or a reload brings it. A reload that brings the
    /// line gets one more touch. A touch of a line that its set holds
    /// records nothing.
    ///
    /// The `ppu_issue_touch_hit_count` capture times a load of a touched
    /// line after touches that find their lines in its set. These hits
    /// do not count toward [`k::PPU_L1_SET_TOUCH_LIMIT`], and the load
    /// still waits for the later reloads of its set. In that capture:
    /// - a hit and 7 touches that miss cost what the 7 misses cost;
    /// - 3 hits and 5 misses cost more than 4 misses and less than 7
    ///   misses cost;
    /// - 4 hits on lines whose ways a reload took, after 4 misses, cost
    ///   about what the 4 misses cost.
    fn touch_present(&mut self, line: Line) {
        if let Some(i) = self.reload_of(line) {
            self.reloads[i].touches += 1;
        }
    }

    /// Whether a touch reload of another line from memory will write a
    /// way of the set of `line`'s effective line. The result is false
    /// while a reload brings `line` to that set.
    ///
    /// A reload counts as a touch reload when a touch waits for it. That
    /// includes a load's reload that a later touch of its line finds.
    fn memory_touch_pending(&self, line: Line) -> bool {
        let set = Self::set_of(line);
        self.reload_of(line).is_none()
            && self.reloads[..self.pending]
                .iter()
                .any(|r| r.touches > 0 && r.from_memory && Self::set_of(r.line) == set)
    }

    /// The cycle that the last reload queued in `line`'s set after the
    /// reload of `line` writes its line.
    ///
    /// The result is `None` in each of these cases:
    /// - no reload brings `line`, or no reload of its set comes after;
    /// - the reloads of its set wait for [`k::PPU_L1_SET_TOUCH_LIMIT`]
    ///   touches or more.
    fn behind(&self, line: Line) -> Option<u64> {
        let first = self.reload_of(line)?;
        let set = Self::set_of(line);
        let in_set = || {
            self.reloads[..self.pending]
                .iter()
                .filter(move |r| Self::set_of(r.line) == set)
        };
        if in_set().map(|r| r.touches).sum::<usize>() >= k::PPU_L1_SET_TOUCH_LIMIT {
            return None;
        }
        self.reloads[first + 1..self.pending]
            .iter()
            .filter(|r| Self::set_of(r.line) == set)
            .map(|r| r.at)
            .max()
    }

    /// Queues at cycle `t` a reload of `line` that writes the line at
    /// cycle `at`, and that `touches` touches wait for. The L1 drops at
    /// once the copy of its real line that another set holds. A load's
    /// reload (`touches` is 0) also drops at once the line that the way
    /// it takes holds.
    ///
    /// [CBE-Handbook p:138 s:6.1.3.10] The copy at the other congruence class is invalidated, and then the data comes in from the L2.
    ///
    /// When the table of reloads is full, the reload that returns first
    /// writes its line at once.
    fn fill(&mut self, t: u64, line: Line, at: u64, touches: usize, from_memory: bool) {
        self.drop_alias(t, line);
        self.forget(line.real);
        if at <= t {
            self.write(line);
            return;
        }
        if self.pending == LINE_CYCLES {
            let first = self.first_back(u64::MAX).unwrap_or(0);
            let early = self.take(first);
            self.write_reload(early);
        }
        let set = Self::set_of(line);
        let way = self.claim_way(set);
        if touches == 0 {
            self.tags.drop_way(set, way);
        }
        self.reloads[self.pending] = Reload {
            line,
            at,
            way,
            touches,
            from_memory,
        };
        self.pending += 1;
    }

    /// The way of `set` that a new line takes: a way that holds no line
    /// and that no reload takes, or else the tree's victim. The tree then
    /// points away from that way.
    fn claim_way(&mut self, set: usize) -> usize {
        let taken = self.reloads[..self.pending]
            .iter()
            .filter(|r| Self::set_of(r.line) == set)
            .fold(self.tags.valid[set], |ways, r| ways | 1 << r.way);
        let free = (!taken).trailing_zeros() as usize;
        let way = if free < k::PPU_L1D_WAYS {
            free
        } else {
            self.tags.victim(set)
        };
        self.tags.touch(set, way);
        way
    }

    /// Write reload `r`'s line into the way it took.
    ///
    /// The L1 first drops the copy of its real line that another set holds.
    ///
    /// [CBE-Handbook p:138 s:6.1.3.10] A line found at the other congruence class is invalidated, and the data from the L2 is placed at the congruence class of the effective address.
    fn write_reload(&mut self, r: Reload) {
        self.drop_tag(r.line.real);
        self.tags.fill_way(Self::set_of(r.line), r.way, r.line.real);
    }

    /// Place `line` in the set of its effective line at once.
    ///
    /// The L1 first drops the copy of its real line that another set holds.
    ///
    /// [CBE-Handbook p:138 s:6.1.3.10] A line found at the other congruence class is invalidated, and the data from the L2 is placed at the congruence class of the effective address.
    fn write(&mut self, line: Line) {
        self.drop_tag(line.real);
        let set = Self::set_of(line);
        let way = self.claim_way(set);
        self.tags.fill_way(set, way, line.real);
    }

    /// Drop real line `real` from the set that holds it.
    fn drop_tag(&mut self, real: u64) {
        if let Some((set, way)) = self.find(real) {
            self.tags.drop_way(set, way);
        }
    }

    /// Drop each queued reload of real line `real`.
    fn forget(&mut self, real: u64) {
        while let Some(i) = self.reloads[..self.pending]
            .iter()
            .position(|r| r.line.real == real)
        {
            self.take(i);
        }
    }

    /// Drop real line `real` at cycle `t`, from the set that holds it and
    /// from each reload that brings it.
    fn invalidate(&mut self, t: u64, real: u64) {
        self.settle(t);
        self.drop_tag(real);
        self.forget(real);
    }

    /// Drop at cycle `t` the copy of `line`'s real line that a set other
    /// than its effective line's set holds, or that a reload brings.
    fn drop_alias(&mut self, t: u64, line: Line) {
        self.settle(t);
        let set = Self::set_of(line);
        if let Some((held, way)) = self.find(line.real) {
            if held != set {
                self.tags.drop_way(held, way);
            }
        }
        while let Some(i) = self.reloads[..self.pending]
            .iter()
            .position(|r| r.line.real == line.real && Self::set_of(r.line) != set)
        {
            self.take(i);
        }
    }

    /// Delays by `stalled` each reload that writes later than `began`.
    fn stretch(&mut self, began: u64, stalled: u64) {
        for r in &mut self.reloads[..self.pending] {
            if r.at > began {
                r.at += stalled;
            }
        }
    }
}

/// How many lines a [`LineCycles`] remembers.
///
/// In the `ppu_issue_touch_forms` capture, a chase sends two touches to
/// memory for each load and loses none of them. In the
/// `ppu_issue_reload_return` capture, no touch of 33 in a pass is lost.
/// A touch waits for a free entry of [`k::PPU_TOUCH_QUEUE_ENTRIES`], so
/// no more touched lines than that are on their way at once. CellGov
/// keeps 64.
const LINE_CYCLES: usize = 64;

const _: () = assert!(
    LINE_CYCLES >= k::PPU_TOUCH_QUEUE_ENTRIES,
    "the table holds every touched line on its way"
);

/// The most recent lines with an operation still under way, each with the
/// cycle that operation completes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct LineCycles {
    /// Each line's number plus one, with its cycle; zero is an empty entry.
    entries: [(u64, u64); LINE_CYCLES],
    /// The latest cycle in `entries`.
    until: u64,
}

impl LineCycles {
    fn new() -> Self {
        Self {
            entries: [(0, 0); LINE_CYCLES],
            until: 0,
        }
    }

    /// Records `cycle` for `line` at cycle `t`.
    ///
    /// The entry it uses is the first of:
    /// - the line's own entry;
    /// - an empty entry, or one that finishes by `t`;
    /// - the entry that finishes first.
    fn record(&mut self, t: u64, line: u64, cycle: u64) {
        let own = self.entries.iter().position(|(tag, _)| *tag == line + 1);
        let slot = own
            .or_else(|| {
                self.entries
                    .iter()
                    .position(|(tag, done)| *tag == 0 || *done <= t)
            })
            .unwrap_or_else(|| {
                (0..LINE_CYCLES)
                    .min_by_key(|i| self.entries[*i].1)
                    .unwrap_or(0)
            });
        self.entries[slot] = (line + 1, cycle);
        self.until = self.until.max(cycle);
    }

    /// The latest cycle recorded for `line`, or 0 when no entry finishes
    /// after `t`. The result can be at or before `t`.
    fn after(&self, t: u64, line: u64) -> u64 {
        if t >= self.until {
            return 0;
        }
        self.entries
            .iter()
            .filter(|(tag, _)| *tag == line + 1)
            .map(|(_, cycle)| *cycle)
            .max()
            .unwrap_or(0)
    }

    /// Delays each cycle later than `began` by `stalled`.
    fn stretch(&mut self, began: u64, stalled: u64) {
        for entry in &mut self.entries {
            if entry.0 != 0 && entry.1 > began {
                entry.1 += stalled;
                self.until = self.until.max(entry.1);
            }
        }
    }

    fn forget(&mut self, line: u64) {
        for entry in &mut self.entries {
            if entry.0 == line + 1 {
                *entry = (0, 0);
            }
        }
    }
}

/// The L1 data cache and the L2, by 128-byte line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Caches {
    l1: L1,
    l2: Tags<{ k::PPU_L2_SETS }, { k::PPU_L2_WAYS }>,
    /// The cycle each touched real line arrives.
    touched: LineCycles,
    /// The first cycle the next touch can send its request.
    touch_free: u64,
    /// The first cycle the next touch can take its request.
    accept_free: u64,
    /// The cycle the last touch that sent a request took it.
    taken: u64,
    /// The turn of the last touch that sent a request.
    last_turn: u64,
    /// The cycle each of the last [`k::PPU_TOUCH_QUEUE_ENTRIES`] touches
    /// that sent a request releases its entry: the cycle its line arrives.
    touch_queue: [u64; k::PPU_TOUCH_QUEUE_ENTRIES],
    /// The cycle a full touch queue released the last touch that sent a
    /// request, or 0 when that touch found the queue with a free entry.
    full_hold: u64,
    /// The cycles from the hold of the last touch that sent a request to
    /// its turn, when that touch and the touch before it found the touch
    /// queue full, else 0. The next load waits as long after it issues,
    /// however late it comes ([`Self::touch_wait`]).
    owed: u64,
    /// The order of the thread's caching-inhibited loads and stores.
    pub(crate) ncu: Ncu,
    /// The first cycle each L1 set can take the next reload.
    ///
    /// A touch that reloads a line holds its L1 set until its trip ends,
    /// plus [`k::PPU_LOAD_MISS_ENTRY_REUSE_CYCLES`]. CellGov takes the
    /// trip's end as the cycle the reload's last beat returns. The evidence is
    /// the `ppu_issue_touch_set_pressure` capture, in cycles a load:
    /// - 1, 2, 4 and 8 touches of L2-held lines in the load's L1 set add
    ///   49, 96, 190 and 370 to a chase through memory;
    /// - 8 such touches spread over 8 sets add 70.
    ///
    /// The same capture has 6 touches in the set add 367, about what 8
    /// add. One hold for each touch gives 6 touches about 290. CellGov does not
    /// model why 6 cost as much as 8.
    ///
    /// A load that misses the L1, an `ldarx` included, waits for its set
    /// and then holds it the same way. In cycles a load of the chase:
    /// - `ppu_issue_touch_set_forms`: a load of an L2-held line in the
    ///   chase's set adds what one touch there adds, and a load and then
    ///   a touch add what two touches add. An `ldarx` after 4 touches in
    ///   its set takes 182 more than one after none.
    /// - `ppu_issue_touch_set_holds`: a load of a line from memory in the
    ///   chase's set adds 408, and an `ldarx` of an L2-held line there
    ///   adds 77. A load from memory in another set adds 410, which
    ///   CellGov does not model, so the 408 does not tell the set's hold
    ///   from that wait.
    reload_free: [u64; k::PPU_L1D_SETS],
    /// Whether the last reload that each L1 set holds is a touch of a
    /// memory line.
    ///
    /// A load of an L2 line in such a set goes to the L2 early enough that
    /// its data returns with that reload's last beat. In the
    /// `ppu_issue_touch_miss_wait` capture, such a load after one memory
    /// touch in its set adds about 437 cycles to a pass. A load of an L2
    /// line in another set adds 44. A demand load of a memory line does
    /// not do this: in the `ppu_issue_load_set_reload` capture, a load of
    /// an L2 line in its set takes 19 cycles longer than one in another
    /// set.
    reload_from_memory: [bool; k::PPU_L1D_SETS],
    /// The cycle each touched real line's L1 set let its request go, for
    /// a touch that waited for its set.
    held: LineCycles,
    /// The cycle each flush or store-back finishes with its real line.
    busy: LineCycles,
    /// The data ERAT. These fill it and wait when they miss:
    /// - each load, store and cache-block instruction;
    /// - each touch that runs or that a caching-inhibited page cancels.
    ///
    /// A touch that a fault cancels and a stream form of `dcbt` use no
    /// entry.
    erat: DataErat,
}

impl Caches {
    pub(crate) fn new() -> Self {
        Self {
            l1: L1::new(),
            l2: Tags::new(),
            touched: LineCycles::new(),
            touch_free: 0,
            accept_free: 0,
            taken: 0,
            last_turn: 0,
            touch_queue: [0; k::PPU_TOUCH_QUEUE_ENTRIES],
            full_hold: 0,
            owed: 0,
            ncu: Ncu::default(),
            reload_free: [0; k::PPU_L1D_SETS],
            reload_from_memory: [false; k::PPU_L1D_SETS],
            held: LineCycles::new(),
            busy: LineCycles::new(),
            erat: DataErat::new(),
        }
    }

    fn line(ra: u64) -> u64 {
        ra / k::PPU_CACHE_LINE_BYTES
    }

    /// The line of the first byte and the line of the last byte of `at`.
    ///
    /// When `at.tail` is `Some`, the last byte's real address is on the
    /// tail's page. An access of no bytes covers the line at its address.
    /// In the `ppu_issue_line_cross_waits` capture, an `lswx` with a byte
    /// count of 0 brings the line at its address into the L1.
    ///
    /// [CBE-Handbook p:135 s:6.1] The L1 data cache has real-addressed tags.
    ///
    /// [CBE-Handbook p:140 s:6.1.5.1] The L2 has a real-address index and real-address tags.
    fn lines(at: Operand) -> (Line, Line) {
        let span = u64::from(at.len.max(1)) - 1;
        let (last_ea, last_ra) = match at.tail {
            Some(t) => (
                at.ea.wrapping_add(span),
                t.ra.saturating_add(span.saturating_sub(u64::from(t.at))),
            ),
            None => {
                // The real address stops at 2^64, and the effective address
                // stops with it. On a thread that does not translate, the
                // last byte's effective line then equals its real line.
                let span = span.min(u64::MAX - at.ra);
                (at.ea.wrapping_add(span), at.ra + span)
            }
        };
        (Line::of(at.ea, at.ra), Line::of(last_ea, last_ra))
    }

    /// Allocate real line `real` in the L2 at cycle `t`, and drop from
    /// the L1 the line that the L2 evicts.
    ///
    /// [CBE-Handbook p:140 s:6.1.5.1] The L2 includes all of the L1 data cache contents.
    ///
    /// The documents do not say how the L2 finds the L1 set of the line
    /// it evicts. The inclusion fixes the result: the line leaves the set
    /// that holds it, and no reload brings it to the L1.
    fn fill_l2(&mut self, t: u64, real: u64) {
        if let Some(evicted) = self.l2.fill(real) {
            self.l1.invalidate(t, evicted);
        }
    }

    /// The lines a load of the bytes of `at` reads, in order: the first
    /// byte's line, then the last byte's line when it is another line.
    ///
    /// A load reads each line with [`Self::load_line`]. In the
    /// `ppu_issue_line_cross` capture, an `ld` or `lmw` whose bytes
    /// reach a flushed line waits for that line from memory. With the
    /// second line in the L1, an `lmw` across two lines costs what it
    /// costs on one line.
    pub(crate) fn load_lines(at: Operand) -> impl Iterator<Item = Line> {
        let (first, last) = Self::lines(at);
        std::iter::once(first).chain((last != first).then_some(last))
    }

    /// A load at cycle `t` of `line`, and the first cycle its L1 miss can
    /// go to the L2.
    ///
    /// A copy of the line in the L1 set of another effective line is no
    /// hit. The L2 then gives the line, because it includes the L1.
    ///
    /// The first of these that applies gives the cycle:
    /// - a load of a line that a touch still brings starts no earlier
    ///   than that touch's request, and no earlier than the cycle that
    ///   [`L1::behind`] gives;
    /// - an L1 hit in a set that a touch reload from memory will write waits
    ///   for the turn of the last touch that sent a request;
    /// - another L1 hit waits for no set;
    /// - an L1 miss, or a load that skips the L1, waits for the turn of
    ///   the last touch that sent a request and for the reloads that its
    ///   L1 set holds. It then holds the set as a touch does. A miss to
    ///   memory also waits until `machine_free`, the first cycle a
    ///   read-and-claim machine of the L2 can fetch the line.
    ///
    /// A load of an L2 line in a set whose last reload is a touch of a
    /// memory line goes to the L2 early, so its data returns with that
    /// touch's last beat.
    ///
    /// In the `ppu_issue_touch_miss_wait` capture, a load of an L2 line in
    /// another set comes 0, 32 or 128 instructions after eight memory
    /// touches. Each such pass takes 1681 to 1687 cycles, so the load
    /// waits until a fixed cycle. At distance 0 that is about 465 cycles
    /// more than a pass with one touch. A load from memory waits the same
    /// way.
    ///
    /// `skip_l1` misses the L1 and leaves it as it was. A load that misses
    /// the L1 writes its line there when its reload returns. A load of a
    /// line that a touch still brings returns with that touch. A reload
    /// from memory returns `memory_trip` cycles after it starts.
    pub(crate) fn load_line(
        &mut self,
        t: u64,
        line: Line,
        skip_l1: bool,
        machine_free: u64,
        memory_trip: u64,
    ) -> (Level, u64) {
        let arrival = self.touched.after(t, line.real);
        let in_flight = !skip_l1 && arrival > t;
        let held = if in_flight {
            self.held.after(t, line.real)
        } else {
            0
        };
        if !skip_l1 && self.l1.lookup(t, line) {
            let behind = if in_flight {
                self.l1.behind(line).unwrap_or(0)
            } else if self.l1.memory_touch_pending(line) {
                self.last_turn
            } else {
                0
            };
            return (Level::L1, held.max(behind));
        }
        let set = L1::set_of(line);
        let level = if self.l2.lookup(line.real) {
            Level::L2
        } else {
            self.fill_l2(t, line.real);
            // [CBE-Handbook p:146 s:6.1.6.3] the L2 ends a prefetch when a
            // demand load of the same address is ahead of it. CellGov keeps
            // the touch's queue entry until the line's arrival, as after a
            // `dcbf` of the line ([`Self::flush`]). The
            // `ppu_issue_touch_kill_entry` capture settles the `dcbf` case.
            // It does not settle a load's: there the load itself holds the
            // thread, so the ninth touch's wait does not show the entry.
            self.touched.forget(line.real);
            self.held.forget(line.real);
            Level::Memory
        };
        let set_free = if level == Level::L2 && self.reload_from_memory[set] {
            self.reload_free[set]
                .saturating_sub(k::PPU_LOAD_MISS_ENTRY_REUSE_CYCLES + k::PPU_L2_LOAD_USE_CYCLES)
        } else {
            self.reload_free[set]
        };
        let queued = if in_flight {
            held
        } else if self.last_turn > t {
            set_free.max(self.last_turn)
        } else {
            set_free
        };
        let queued = if level == Level::Memory {
            queued.max(machine_free)
        } else {
            queued
        };
        let back = if in_flight {
            arrival
        } else {
            let trip = match level {
                Level::Memory => memory_trip,
                Level::L1 | Level::L2 => k::PPU_L2_LOAD_USE_CYCLES,
            };
            let back = t.max(queued) + trip;
            self.reload_free[set] = back + k::PPU_LOAD_MISS_ENTRY_REUSE_CYCLES;
            self.reload_from_memory[set] = false;
            back
        };
        if !skip_l1 {
            self.l1.fill(t, line, back, 0, level == Level::Memory);
        }
        (level, queued)
    }

    /// A store at cycle `t` of the bytes of `at`: the L1 keeps its copy
    /// of each line current, and the L2 allocates each line it misses.
    ///
    /// The result holds the real address of each line that the L2 did not
    /// hold, the first byte's line first. The tags take each line at once,
    /// so a later load finds it in the L2.
    pub(crate) fn store_misses(&mut self, t: u64, at: Operand) -> [Option<u64>; 2] {
        let (first, last) = Self::lines(at);
        let missed = |line: Line, level: Level| {
            (level == Level::Memory).then_some(line.real * k::PPU_CACHE_LINE_BYTES)
        };
        let first_miss = missed(first, self.store_line(t, first));
        let last_miss = if last == first {
            None
        } else {
            missed(last, self.store_line(t, last))
        };
        [first_miss, last_miss]
    }

    /// A store to `line` at cycle `t`, and where the L2 found the line.
    /// The L1 drops a copy of the line in the set of another effective
    /// line, and places no line.
    ///
    /// [CBE-Handbook p:135 s:6.1.3.1] The L1 data cache does not allocate on a write.
    ///
    /// The documents do not say what a store does with that copy.
    /// [CBE-Handbook p:138 s:6.1.3.10] invalidates the copy in the other
    /// congruence class on an access. CellGov applies that rule to a store,
    /// without the reload.
    fn store_line(&mut self, t: u64, line: Line) -> Level {
        self.l1.drop_alias(t, line);
        let level = if self.l2.lookup(line.real) {
            Level::L2
        } else {
            self.fill_l2(t, line.real);
            Level::Memory
        };
        self.l2.modify(line.real);
        level
    }

    /// `dcbz` at cycle `t`: drop the line at real address `ra` from the
    /// L1 and allocate it in the L2.
    ///
    /// [CBE-Handbook p:723 s:A.1.2] `dcbz` invalidates the L1 line on its
    /// way to the L2; allocation and zeroing occur at the L2.
    ///
    /// [CBE-Handbook p:147 s:6.1.6.4] When the line that `dcbz` addresses is present in the L1, the L1 invalidates it before the operation goes to the L2.
    pub(crate) fn zero(&mut self, t: u64, ra: u64) {
        let line = Self::line(ra);
        self.l1.invalidate(t, line);
        if !self.l2.lookup(line) {
            self.fill_l2(t, line);
        }
        self.l2.modify(line);
    }

    /// A `dcbt` or `dcbtst` at cycle `t`: reload the line at real address
    /// `ra` into the L2, and into the L1 set of effective address `ea`.
    /// Remember the cycle it arrives.
    ///
    /// A cancelled touch (`ra` is `None`) changes nothing:
    /// - it fills no L1 or L2 line;
    /// - it sends no request, so the next touch can send its request as
    ///   early as before;
    /// - it records no arrival.
    ///
    /// [CBE-Handbook p:145 s:6.1.6.2] a touch acts like a load from the
    /// viewpoint of the cache hierarchy; with TH = '0000' the L1 is
    /// reloaded as well as the L2.
    ///
    /// [CBE-Handbook p:145 s:6.1.6.2] A touch that the PPE cancels does not reload the cache.
    ///
    /// [CBE-Handbook p:146 s:6.1.6.2] one cache line is requested at a
    /// time, from the L2 or from memory.
    ///
    /// The touch's request waits for the reloads that the L1 set of `ea`
    /// holds, and its own reload then holds that set. A touch of a line
    /// that an earlier touch still brings waits for no set and holds none.
    /// A touch of a line that a reload brings to the set of `ea` sends no
    /// request, and waits for that reload.
    ///
    /// The touch checks the L1 when it runs. Its reload takes a way of the
    /// set at once, and writes the line into that way when the line
    /// arrives.
    ///
    /// [CBE-Handbook p:145 s:6.1.6.2] A touch that reloads a cache line updates the replacement information of the cache.
    ///
    /// A request for a line from memory goes no earlier than
    /// `machine_free`, the first cycle a read-and-claim machine of the L2
    /// can fetch it.
    ///
    /// [CBE-Handbook p:143 s:6.1.5.6] Prefetches use read-and-claim state machines, up to a configured limit.
    ///
    /// A touch that sends a request takes it no earlier than
    /// [`k::PPU_TOUCH_ISSUE_INTERVAL_CYCLES`] after the touch before it.
    /// When the lines of [`k::PPU_TOUCH_QUEUE_ENTRIES`] touches are on
    /// their way, the queue is full. A touch that finds it full:
    /// - holds the thread until the first of those lines arrives, or, when
    ///   the touch before it also found the queue full, no later than
    ///   [`k::PPU_TOUCH_FULL_INTERVAL_CYCLES`] after that touch's hold;
    /// - takes its request at its turn.
    ///
    /// CellGov holds a run of touches in one L1 set the same way. A touch
    /// in that set past the eighth does not hold the thread one memory
    /// trip. In the `ppu_issue_touch_set_run_memory` capture, each touch
    /// reaches memory, and:
    /// - 16 touches in one set add about 680 cycles to a pass of 8 there;
    /// - 16 touches spread over sets add about 750 to a pass of 8.
    ///
    /// In the `ppu_issue_touch_set_run` capture, all but one of a pass's
    /// touches in one set find their lines in the L2. There, 16 such
    /// touches add about 340 cycles to a pass of 8.
    ///
    /// A touch that finds the queue full after a touch that also found it
    /// full leaves the next load a wait ([`Self::touch_wait`]).
    ///
    /// The accepted cycle in the result is the cycle it takes the request,
    /// or `t` for a touch that sends no request. The request itself goes
    /// at the touch's turn, which can be later. The thread waits only for
    /// a full queue: the held cycle in the result.
    pub(crate) fn touch_after(
        &mut self,
        t: u64,
        ea: u64,
        ra: Option<u64>,
        machine_free: u64,
    ) -> Touched {
        let sent_none = Touched {
            accepted: t,
            held: t,
            fetch: None,
        };
        let Some(ra) = ra else {
            return sent_none;
        };
        let line = Line::of(ea, ra);
        if self.l1.lookup(t, line) {
            self.l1.touch_present(line);
            return sent_none;
        }
        let entry = (0..k::PPU_TOUCH_QUEUE_ENTRIES)
            .min_by_key(|&i| self.touch_queue[i])
            .unwrap_or(0);
        let free = self.touch_queue[entry];
        let full = free > t;
        let full_run = full && self.full_hold != 0;
        let held = match (full, self.full_hold) {
            (false, _) => t,
            (true, 0) => free,
            (true, last) => free.min(last + k::PPU_TOUCH_FULL_INTERVAL_CYCLES).max(t),
        };
        self.full_hold = if full { held } else { 0 };
        let accepted = held.max(self.accept_free);
        let slot = accepted.max(self.touch_free);
        let accepted = if full { slot } else { accepted };
        self.accept_free = accepted + k::PPU_TOUCH_ISSUE_INTERVAL_CYCLES;
        self.taken = accepted;
        self.last_turn = slot;
        self.owed = if full_run { slot - held } else { 0 };
        let from_memory = !self.l2.lookup(line.real);
        let (interval, trip) = if from_memory {
            self.fill_l2(t, line.real);
            (k::PPU_TOUCH_INTERVAL_CYCLES, k::PPU_MEMORY_LOAD_USE_CYCLES)
        } else {
            (k::PPU_TOUCH_L2_INTERVAL_CYCLES, k::PPU_L2_LOAD_USE_CYCLES)
        };
        self.touch_free = slot + interval;
        let earlier = self.touched.after(t, line.real);
        let set = L1::set_of(line);
        let machine = if from_memory { machine_free } else { 0 };
        let sent = if earlier > t {
            slot.max(machine)
        } else {
            let sent = slot.max(self.reload_free[set]).max(machine);
            self.reload_free[set] = sent + trip + k::PPU_LOAD_MISS_ENTRY_REUSE_CYCLES;
            self.reload_from_memory[set] = from_memory;
            if sent > slot {
                self.held.record(t, line.real, sent);
            }
            sent
        };
        // [CBE-Handbook p:138 s:6.1.3.10] A copy in the other congruence class is reloaded from the L2, so it arrives no earlier than an earlier touch brings the line there.
        let arrival = (sent + trip).max(earlier);
        self.l1.fill(t, line, arrival, 1, from_memory);
        self.touched.record(t, line.real, arrival);
        self.touch_queue[entry] = arrival;
        Touched {
            accepted,
            held,
            fetch: from_memory.then_some(sent),
        }
    }

    /// The first cycle a load issued at cycle `t` can start, for the
    /// touches before it. The load waits for each of these:
    /// - the cycle the last touch that sent a request took it;
    /// - the cycles from the hold of the last touch to its turn, counted
    ///   from `t`, when that touch and the touch before it found the
    ///   touch queue full, and `t` is at least
    ///   [`k::PPU_TOUCH_FULL_INTERVAL_CYCLES`] after that hold.
    ///
    /// A load issued sooner after that hold is in the run, where the next
    /// touch could still come. Its wait for the last touch's request
    /// already holds the cycles from the hold to the turn, so it waits for
    /// nothing more.
    ///
    /// Each call clears the debt, so the next load waits only for the last
    /// touch's request.
    ///
    /// In the `ppu_issue_touch_run_distance` capture, a load of a line
    /// that the L1 holds after a run of 128 touches adds about 4000
    /// cycles to the pass. It adds as much whether 0 or 800 dependent
    /// `mulld`, or 2000 no-ops, come between the run and the load. After
    /// 32 touches the load adds 335 to 470 cycles at each distance.
    ///
    /// In the `ppu_issue_touch_run` capture, a load of the last touched
    /// line after the 800 `mulld` adds about 3950 cycles to a pass of 128
    /// touches. That is about what the load of an L1 line at that distance
    /// adds in the `ppu_issue_touch_run_distance` capture, so the run's
    /// lines arrive during the chain.
    ///
    /// No capture times a load long after a run with only one touch that
    /// found the queue full. In the `ppu_issue_reload_return` capture, a
    /// load right after such a run of 9 touches costs the console less
    /// than it costs CellGov, so CellGov leaves that run nothing to owe.
    pub(crate) fn touch_wait(&mut self, t: u64) -> u64 {
        let in_run = t < self.full_hold + k::PPU_TOUCH_FULL_INTERVAL_CYCLES;
        let owed = if in_run { 0 } else { self.owed };
        let wait = self.taken.max(t + owed);
        self.owed = 0;
        wait
    }

    /// The cycle the last line that a touch brings arrives, or 0 before
    /// any such touch. A caching-inhibited load waits for it.
    pub(crate) fn touch_arrived(&self) -> u64 {
        self.touch_queue.iter().copied().max().unwrap_or(0)
    }

    /// The cycles a touch of effective address `ea` waits for the data
    /// ERAT on a miss, else 0:
    /// - [`k::PPU_TOUCH_DERAT_MISS_CYCLES`] for a touch that runs;
    /// - [`k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES`] for a cancelled
    ///   touch (`ra` is `None`).
    ///
    /// A cancelled touch misses an entry that a cancelled touch loaded
    /// ([`DataErat::translate_cancelled`]).
    pub(crate) fn touch_translation(&mut self, ea: u64, ra: Option<u64>) -> u64 {
        match ra {
            Some(_) if !self.erat.translate(ea) => k::PPU_TOUCH_DERAT_MISS_CYCLES,
            None if !self.erat.translate_cancelled(ea) => k::PPU_CANCELLED_TOUCH_DERAT_MISS_CYCLES,
            _ => 0,
        }
    }

    /// The cycles that a cache-block instruction or a caching-inhibited
    /// store at effective address `ea` waits for the data ERAT:
    /// [`k::PPU_CACHE_OP_DERAT_MISS_CYCLES`] on a miss, else 0.
    pub(crate) fn block_translation(&mut self, ea: u64) -> u64 {
        if self.erat.translate(ea) {
            0
        } else {
            k::PPU_CACHE_OP_DERAT_MISS_CYCLES
        }
    }

    /// The cycles that a caching-inhibited load at effective address `ea`
    /// waits for the data ERAT: [`k::PPU_DERAT_MISS_CYCLES`] on a miss,
    /// else 0.
    pub(crate) fn inhibited_load_translation(&mut self, ea: u64) -> u64 {
        if self.erat.translate(ea) {
            0
        } else {
            k::PPU_DERAT_MISS_CYCLES
        }
    }

    /// The cycles a cacheable load or store of the bytes of `at` waits for
    /// the data ERAT: [`k::PPU_DERAT_MISS_CYCLES`] when its bytes are in
    /// one 4 KB block that misses. An access across two blocks pays
    /// [`k::PPU_DERAT_CROSS_MISS_CYCLES`] for each block of its first and
    /// last byte that misses.
    ///
    /// The documents do not say what an access across two blocks costs.
    /// CellGov reloads each translation in turn, since
    /// [CBE-Handbook p:319 s:10.7.2.3] the PPE allows one outstanding D-ERAT
    /// miss.
    pub(crate) fn access_translation(&mut self, at: Operand) -> u64 {
        let (first, last) = Self::lines(at);
        let ea = |line: Line| line.index * k::PPU_CACHE_LINE_BYTES;
        let mut misses = u64::from(!self.erat.translate(ea(first)));
        if ea(last) >> SMALL_PAGE_LOG2 == ea(first) >> SMALL_PAGE_LOG2 {
            return misses * k::PPU_DERAT_MISS_CYCLES;
        }
        misses += u64::from(!self.erat.translate(ea(last)));
        misses * k::PPU_DERAT_CROSS_MISS_CYCLES
    }

    /// The latest cycle a touched line of the bytes of `at` arrives.
    ///
    /// The result is 0 when no touch of those lines is on its way at
    /// cycle `t`. A result at or before `t` means the lines are present.
    pub(crate) fn arrival(&self, t: u64, at: Operand) -> u64 {
        let (first, last) = Self::lines(at);
        self.touched
            .after(t, first.real)
            .max(self.touched.after(t, last.real))
    }

    /// The latest cycle a flush or store-back finishes with a line of the
    /// bytes of `at`.
    ///
    /// The result is 0 when no flush or store-back of those lines is under
    /// way at cycle `t`. A result at or before `t` means the lines are free.
    ///
    /// [CBE-Handbook p:147 s:6.1.6.5] `dcbf` and `dcbst` can complete
    /// before the operation they cause completes.
    pub(crate) fn busy(&self, t: u64, at: Operand) -> u64 {
        let (first, last) = Self::lines(at);
        self.busy
            .after(t, first.real)
            .max(self.busy.after(t, last.real))
    }

    /// Delays by `stalled` each cycle later than `began` of:
    /// - a touched line's arrival;
    /// - the cycle a touched line's L1 set let its request go;
    /// - an L1 set's next free reload;
    /// - the cycle a reload writes its line into the L1;
    /// - the cycle a full touch queue released the last touch;
    /// - the NCU's cycles of the caching-inhibited loads and stores
    ///   ([`Ncu::stretch`]).
    pub(crate) fn stretch_touches(&mut self, began: u64, stalled: u64) {
        self.ncu.stretch(began, stalled);
        for free in &mut self.touch_queue {
            if *free > began {
                *free += stalled;
            }
        }
        if self.full_hold > began {
            self.full_hold += stalled;
        }
        self.touched.stretch(began, stalled);
        self.held.stretch(began, stalled);
        self.l1.stretch(began, stalled);
        for free in &mut self.reload_free {
            if *free > began {
                *free += stalled;
            }
        }
    }

    /// A `dcbf` at cycle `t`: drop the line at real address `ra` from the
    /// L1 and the L2.
    ///
    /// [CBE-Handbook p:147 s:6.1.6.5] `dcbf` writes a modified line back
    /// and invalidates it in all caches.
    ///
    /// A touch that still brings the line keeps its touch queue entry
    /// until the line's arrival. In the `ppu_issue_touch_kill_entry`
    /// capture, a ninth touch after 8 touches adds about 350 cycles to a
    /// pass. After a `dcbf` of the first touched line, it adds about 425.
    ///
    /// The result is a pair: whether the L2 held the line, and whether a
    /// store modified it.
    pub(crate) fn flush(&mut self, t: u64, ra: u64) -> (bool, bool) {
        let line = Self::line(ra);
        let held = self.l2.find(line).is_some();
        let modified = self.l2.is_modified(line);
        let cycles = if modified {
            k::PPU_DCBF_MODIFIED_LINE_BUSY_CYCLES
        } else {
            k::PPU_DCBF_LINE_BUSY_CYCLES
        };
        self.l1.invalidate(t, line);
        self.l2.invalidate(line);
        self.touched.forget(line);
        self.held.forget(line);
        self.busy.record(t, line, t + cycles);
        (held, modified)
    }

    /// A `dcbst` at cycle `t`: the line at real address `ra` stays valid.
    ///
    /// [CBE-Handbook p:147 s:6.1.6.5] `dcbst` writes a modified line back
    /// and leaves it valid.
    ///
    /// [CBE-Handbook p:138 s:6.1.3.11] The L1 data cache never holds modified data, so a `dcbst` leaves the L1 as it was.
    pub(crate) fn store_back(&mut self, t: u64, ra: u64) {
        let line = Self::line(ra);
        let cycles = if self.l2.write_back(line) {
            k::PPU_DCBST_MODIFIED_LINE_BUSY_CYCLES
        } else {
            k::PPU_DCBST_LINE_BUSY_CYCLES
        };
        self.busy.record(t, line, t + cycles);
    }

    /// This thread's entries in each class of the data ERAT, for the other
    /// PPE thread.
    pub(crate) fn erat_entries(&self) -> [DeratClass; k::PPU_DERAT_CLASSES] {
        self.erat.published()
    }

    pub(crate) fn share_erat(
        &mut self,
        sibling: &[DeratClass; k::PPU_DERAT_CLASSES],
        source: Option<UnitId>,
    ) {
        self.erat.share(sibling, source);
    }

    /// The thread whose data ERAT entries the last [`Self::share_erat`]
    /// took, or `None`.
    pub(crate) fn erat_source(&self) -> Option<UnitId> {
        self.erat.seen_source()
    }

    pub(crate) fn set_erat_context(&mut self, context: Context) {
        self.erat.set_context(context);
    }

    pub(crate) fn invalidate_erat(&mut self, what: Invalidation) {
        self.erat.invalidate(what);
    }
}

#[cfg(test)]
impl Caches {
    /// Whether the L1 set of `ea`'s line holds the real line of `ra`
    /// after each reload writes its line, and whether the L2 holds that
    /// real line. The query moves no tree.
    pub(crate) fn holds(&self, ea: u64, ra: u64) -> (bool, bool) {
        let line = Line::of(ea, ra);
        let mut l1 = self.l1.clone();
        l1.settle(u64::MAX);
        let held = l1.tags.way_of(L1::set_of(line), line.real).is_some();
        (held, self.l2.find(line.real).is_some())
    }

    /// [`Self::store_misses`] as [`Level::Memory`] when the L2 did not
    /// hold a line of the bytes, and [`Level::L2`] otherwise.
    pub(crate) fn store(&mut self, t: u64, at: Operand) -> Level {
        if self.store_misses(t, at).iter().any(Option::is_some) {
            Level::Memory
        } else {
            Level::L2
        }
    }

    /// A load at cycle `t` of the bytes of `at`, each line of it read with
    /// [`Self::load_line`] with the mean trip of the `ppu_issue_timing`
    /// chase, [`k::PPU_MEMORY_LOAD_USE_CYCLES`]. It models no data ERAT,
    /// so the trip is neither [`k::PPU_MEMORY_LOAD_ERAT_HIT_CYCLES`] nor
    /// [`k::PPU_MEMORY_LOAD_ERAT_MISS_CYCLES`]. It returns:
    /// - the level of the farthest line it reads;
    /// - the first cycle its L1 misses can go to the L2, or 0.
    pub(crate) fn load_after(
        &mut self,
        t: u64,
        at: Operand,
        skip_l1: bool,
        machine_free: u64,
    ) -> (Level, u64) {
        Self::load_lines(at).fold((Level::L1, 0), |(level, queued), line| {
            let (l, q) = self.load_line(
                t,
                line,
                skip_l1,
                machine_free,
                k::PPU_MEMORY_LOAD_USE_CYCLES,
            );
            (level.max(l), queued.max(q))
        })
    }

    /// [`Self::load_after`] with every read-and-claim machine free.
    pub(crate) fn load_queued(&mut self, t: u64, at: Operand, skip_l1: bool) -> (Level, u64) {
        self.load_after(t, at, skip_l1, 0)
    }

    /// [`Self::load_queued`] at cycle 0, without the cycle its misses can
    /// start.
    pub(crate) fn load(&mut self, at: Operand, skip_l1: bool) -> Level {
        self.load_queued(0, at, skip_l1).0
    }

    /// [`Self::touch_after`] with every read-and-claim machine free. The
    /// result is the first cycle at or after `t` that the touch before it
    /// lets go, or `t` for a touch that sends no request.
    pub(crate) fn touch(&mut self, t: u64, ea: u64, ra: Option<u64>) -> u64 {
        let free = self.touch_free;
        let accepted = self.touch_after(t, ea, ra, 0).accepted;
        if self.touch_free == free {
            t
        } else {
            accepted.max(free)
        }
    }

    /// Loads the data ERAT with the translation of effective address `ea`.
    pub(crate) fn warm_translation(&mut self, ea: u64) {
        self.erat.translate(ea);
    }

    /// The first cycle the next touch can send its request.
    pub(crate) fn touch_free(&self) -> u64 {
        self.touch_free
    }

    /// The first cycle the L1 set of `ea`'s line can take the next reload.
    pub(crate) fn reload_free(&self, ea: u64) -> u64 {
        self.reload_free[L1::set_of(Line::of(ea, ea))]
    }
}
