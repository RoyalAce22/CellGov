//! A tag-only model of the PPE's data ERAT, the array that translates
//! the effective address of each data access.
//!
//! [CBE-Handbook p:148 s:6.1.7] The PPE has a 64-entry, 2-way set-associative data ERAT, shared by both threads.
//! [CBE-Handbook p:81 s:4.2.4.1] Each ERAT entry translates an aligned 4 KB area, also for a large page.
//! [CBE-Handbook p:82 s:4.2.4.2] The ERATs replace by a 1-bit least recently used policy.
//! [CBE-Handbook p:81 s:4.2.4.1] An entry belongs to the thread that loaded it, and each entry also records the MSR translation mode it was loaded in.
//! [CBE-Handbook p:82 s:4.2.4.2] `slbia`, `slbie` and `tlbie` invalidate ERAT entries.
//!
//! Each thread keeps its own copy of the array. A way that holds an entry
//! of the other PPE thread is a sibling way: it never hits, and a miss
//! can replace it. At the start of a batch, the thread takes the other
//! thread's entries from its issue pressure ([`DataErat::share`]).
//! These load the array:
//! - each load, store and cache-block instruction, `icbi` included;
//! - each touch that runs or that a caching-inhibited page cancels.
//!
//! A touch that a fault cancels and a stream form of `dcbt` do not.
//!
//! An entry hits only an access whose [`Context`] has the MSR bits of the
//! access that loaded it. The handbook does not name the D-ERAT's bits.
//! CellGov compares the four bits that affect a data access: SF, DR, PR
//! and HV. IR affects only an instruction fetch.
//!
//! A `tlbie` or `tlbiel` invalidates the other thread's entries too, but
//! the model drops them only from this thread's copy. Each supervisor
//! state that CellGov runs refuses both instructions, so no thread reaches
//! the difference.
//!
//! In the `ppu_issue_derat_shared` capture, loads of two blocks of one
//! class in turn miss the ERAT beside a sibling that loads a third block
//! of the class, or one of the two blocks, and hit beside a sibling that
//! loads a block of another class.
//!
//! An entry that a cancelled touch loads serves a later load or store of
//! its block, and a later cancelled touch misses it. In the
//! `ppu_issue_derat_cancelled_touch` capture, two cancelled touches of one
//! block each wait for the ERAT. In the `ppu_issue_derat_inhibited_pairs`
//! capture, a cancelled touch after a store to its block waits for none,
//! and a store after a cancelled touch waits for none. In the
//! `ppu_issue_derat_cancelled_mixed` capture, a cancelled touch, a store
//! and a cancelled touch of one block wait 30 cycles in all, as the first
//! two do, so the store ends the entry's mark.

use cellgov_event::UnitId;
use cellgov_exec::DeratClass;
use cellgov_ps3_abi::hw::ppu_issue as k;
use cellgov_ps3_abi::hw::ppu_mmu::SMALL_PAGE_LOG2;
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_HV, MSR_PR, MSR_SF};

/// The MSR bits that an entry records, as they lie in the MSR.
const MODE_BITS: u64 = MSR_SF | MSR_DR | MSR_PR | MSR_HV;

/// The state that a data access translates in, which an entry records
/// when the access loads it.
///
/// A thread with no supervisor registers has one context,
/// [`Context::DEFAULT`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Context {
    /// MSR\[SF\], MSR\[DR\], MSR\[PR\] and MSR\[HV\], in their MSR places.
    mode: u64,
    /// The class bit of the SLB entry that translates the access, `false`
    /// for an access in real mode. `None` for a thread with no supervisor
    /// registers, and for an access with no valid SLB entry. Such an
    /// access loads no entry. A load, a store or a cache-block instruction
    /// takes a segment interrupt and never retires. A touch is cancelled.
    ///
    /// [CBE-Handbook p:145 s:6.1.6.2] A segment fault cancels a touch with no exception.
    segment_class: Option<bool>,
}

impl Context {
    /// The context of every access of a thread with no supervisor
    /// registers.
    pub(crate) const DEFAULT: Self = Self {
        mode: 0,
        segment_class: None,
    };

    /// The context of an access under `msr`, which the SLB entry of
    /// class `segment_class` translates.
    pub(crate) fn new(msr: u64, segment_class: Option<bool>) -> Self {
        Self {
            mode: msr & MODE_BITS,
            segment_class,
        }
    }
}

/// The entries that an `slbie`, `slbia`, `tlbie` or `tlbiel` invalidates.
///
/// [CBE-Handbook p:82 s:4.2.4.2] `slbia` invalidates the entries of its own thread only.
/// [CBE-Handbook p:82 s:4.2.4.2] `slbie` invalidates the entries whose thread and SLB class match its thread and its class.
/// [CBE-Handbook p:737 s:A.2.2.3] A `tlbie` or `tlbiel` with L = 1 invalidates every ERAT entry.
/// [CBE-Handbook p:82 s:4.2.4.2] With L = 0, it invalidates each entry whose EA bits 47:51 match its RB bits 47:51.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Invalidation {
    /// `slbia`: every entry of this thread.
    Thread,
    /// `slbie`: every entry of this thread that an SLB entry of this
    /// class translated.
    SegmentClass(bool),
    /// `tlbie` or `tlbiel` with L = 0: every entry of this ERAT class.
    /// EA bits 47:51 are the class.
    Class(usize),
    /// `tlbie` or `tlbiel` with L = 1: every entry.
    All,
}

/// What one way of a class holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Empty,
    /// This thread's entry for an effective block number, in the context
    /// of the access that loaded it. The flag is whether a cancelled touch
    /// loaded it.
    Own {
        block: u64,
        context: Context,
        cancelled: bool,
    },
    /// An entry of the other PPE thread.
    Sibling,
}

impl Way {
    /// Whether `what` invalidates this way.
    fn invalidated_by(self, what: Invalidation, class: usize) -> bool {
        match (what, self) {
            (_, Way::Empty) => false,
            (Invalidation::All, _) => true,
            (Invalidation::Class(c), _) => c == class,
            (Invalidation::Thread, Way::Own { .. }) => true,
            (Invalidation::SegmentClass(c), Way::Own { context, .. }) => {
                context.segment_class == Some(c)
            }
            (Invalidation::Thread | Invalidation::SegmentClass(_), Way::Sibling) => false,
        }
    }
}

/// The data ERAT's entries, by the effective 4 KB block each translates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DataErat {
    /// The entry of each way, by class.
    ways: [[Way; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
    /// The way of each class that the class used less recently.
    next: [usize; k::PPU_DERAT_CLASSES],
    /// This thread's lookups in each class, as a count that wraps.
    uses: [u32; k::PPU_DERAT_CLASSES],
    /// This thread's invalidations of its own entries in each class, as a
    /// count that wraps.
    drops: [u32; k::PPU_DERAT_CLASSES],
    /// The other thread's entries as the last [`Self::share`] took them.
    seen: [DeratClass; k::PPU_DERAT_CLASSES],
    /// The thread that gave [`Self::seen`].
    seen_source: Option<UnitId>,
    /// The context of the next lookup ([`Self::set_context`]).
    context: Context,
}

impl DataErat {
    pub(crate) fn new() -> Self {
        const {
            assert!(
                k::PPU_DERAT_WAYS == 2,
                "one bit picks the way a miss replaces"
            )
        };
        Self {
            ways: [[Way::Empty; k::PPU_DERAT_WAYS]; k::PPU_DERAT_CLASSES],
            next: [0; k::PPU_DERAT_CLASSES],
            uses: [0; k::PPU_DERAT_CLASSES],
            drops: [0; k::PPU_DERAT_CLASSES],
            seen: [DeratClass::EMPTY; k::PPU_DERAT_CLASSES],
            seen_source: None,
            context: Context::DEFAULT,
        }
    }

    /// Sets the context that the lookups after it translate in, until the
    /// next call.
    pub(crate) fn set_context(&mut self, context: Context) {
        self.context = context;
    }

    /// Drops the entries that `what` invalidates.
    ///
    /// A miss in a class then fills an empty way first. A class that loses
    /// an entry of this thread counts one drop, so that the other thread
    /// can fill the freed ways ([`Self::share`]).
    pub(crate) fn invalidate(&mut self, what: Invalidation) {
        for class in 0..k::PPU_DERAT_CLASSES {
            let mut own = false;
            let mut empty = None;
            for (w, way) in self.ways[class].iter_mut().enumerate() {
                if way.invalidated_by(what, class) {
                    own |= matches!(way, Way::Own { .. });
                    *way = Way::Empty;
                    empty.get_or_insert(w);
                }
            }
            if let Some(w) = empty {
                self.next[class] = w;
            }
            if own {
                self.drops[class] = self.drops[class].wrapping_add(1);
            }
        }
    }

    /// Whether an entry translates effective address `ea` for a load, a
    /// store, a touch that runs or a cache-block instruction. A miss loads
    /// the translation into the way that its class used less recently.
    pub(crate) fn translate(&mut self, ea: u64) -> bool {
        let (class, way, hit) = self.find(ea);
        self.set_cancelled(class, way, false);
        hit
    }

    /// Whether an entry translates effective address `ea` for a cancelled
    /// touch. An entry that a cancelled touch loaded is no hit. A miss
    /// loads the translation as [`Self::translate`] does, and marks the
    /// entry as a cancelled touch's.
    pub(crate) fn translate_cancelled(&mut self, ea: u64) -> bool {
        let (class, way, hit) = self.find(ea);
        let marked = matches!(
            self.ways[class][way],
            Way::Own {
                cancelled: true,
                ..
            }
        );
        let served = hit && !marked;
        self.set_cancelled(class, way, !served);
        served
    }

    /// This thread's entries in each class, for the other PPE thread.
    pub(crate) fn published(&self) -> [DeratClass; k::PPU_DERAT_CLASSES] {
        std::array::from_fn(|c| DeratClass {
            ways: self.ways[c]
                .iter()
                .filter(|w| matches!(w, Way::Own { .. }))
                .count() as u8,
            uses: self.uses[c],
            drops: self.drops[c],
        })
    }

    /// Takes the other PPE thread's entries, as [`Self::published`] of
    /// thread `source` gives them.
    ///
    /// When `source` is not the thread of the last call, the counts of
    /// `sibling` become the counts seen, and no way changes. The counts of
    /// two threads tell nothing about the lookups of either.
    ///
    /// Otherwise each class of `sibling` changes this thread's ways by what
    /// changed in it since the last call:
    /// - with a new use count, the class takes as sibling ways the ways
    ///   that `sibling` gives it. These are the most recently used ways,
    ///   and they replace this thread's less recently used entries first;
    /// - with a new drop count alone, the class empties the sibling ways
    ///   past the ways that `sibling` gives it, and keeps the recency of
    ///   the other ways;
    /// - a class with neither keeps its ways.
    ///
    /// [CBE-Handbook p:82 s:4.2.4.2] The ERATs replace by a 1-bit least recently used policy.
    /// Only a lookup makes the other thread's entry the more recent. Its
    /// ways fall without a lookup or a drop only when this thread's entries
    /// take them, and this thread's array already shows that.
    ///
    /// A new use count shows only lookups made after the last call. The
    /// caller therefore calls `share` at each batch, also while `source` is
    /// blocked, with the counts that `source` last published.
    pub(crate) fn share(
        &mut self,
        sibling: &[DeratClass; k::PPU_DERAT_CLASSES],
        source: Option<UnitId>,
    ) {
        if source != self.seen_source {
            self.seen_source = source;
            self.seen = *sibling;
            return;
        }
        for (class, &theirs) in sibling.iter().enumerate() {
            let seen = self.seen[class];
            self.seen[class] = theirs;
            let ways = usize::from(theirs.ways).min(k::PPU_DERAT_WAYS);
            if theirs.uses != seen.uses {
                self.take_ways(class, ways);
            } else if theirs.drops != seen.drops {
                self.free_ways(class, ways);
            }
        }
    }

    /// The thread whose entries the last [`Self::share`] took, or `None`.
    pub(crate) fn seen_source(&self) -> Option<UnitId> {
        self.seen_source
    }

    /// Empties the sibling ways of `class` past `count`, and points the
    /// class's next miss at the first way it empties.
    fn free_ways(&mut self, class: usize, count: usize) {
        let mut left = count;
        let mut emptied = None;
        for (w, way) in self.ways[class].iter_mut().enumerate() {
            if *way != Way::Sibling {
                continue;
            }
            if left > 0 {
                left -= 1;
            } else {
                *way = Way::Empty;
                emptied.get_or_insert(w);
            }
        }
        if let Some(w) = emptied {
            self.next[class] = w;
        }
    }

    /// Gives `count` ways of `class` to the other thread's entries, as its
    /// most recently used ways. This thread's more recent entry stays when
    /// a way is left for it.
    fn take_ways(&mut self, class: usize, count: usize) {
        let ways = &mut self.ways[class];
        let mru = 1 - self.next[class];
        // This thread keeps its most recent entries, as many as the ways
        // the sibling leaves.
        let mut kept = [false; k::PPU_DERAT_WAYS];
        let mut room = k::PPU_DERAT_WAYS - count;
        for w in [mru, 1 - mru] {
            if room > 0 && matches!(ways[w], Way::Own { .. }) {
                kept[w] = true;
                room -= 1;
            }
        }
        let (mut given, mut empty, mut own) = (0, None, None);
        for (w, way) in ways.iter_mut().enumerate() {
            if kept[w] {
                own = Some(w);
            } else if given < count {
                *way = Way::Sibling;
                given += 1;
            } else {
                *way = Way::Empty;
                empty.get_or_insert(w);
            }
        }
        // The sibling's ways are the most recent, so a miss replaces an
        // empty way first, then this thread's entry. With no sibling way,
        // this thread's two entries keep their order.
        let lru = empty.or(own.filter(|_| count > 0));
        if let Some(w) = lru {
            self.next[class] = w;
        }
    }

    fn set_cancelled(&mut self, class: usize, way: usize, mark: bool) {
        if let Way::Own { cancelled, .. } = &mut self.ways[class][way] {
            *cancelled = mark;
        }
    }

    /// The class and the way that hold the block of `ea` after a lookup,
    /// and whether the block was there in the current context's MSR bits.
    /// A miss puts the block in the way that its class used less recently.
    /// The class then points away from that way.
    fn find(&mut self, ea: u64) -> (usize, usize, bool) {
        let block = ea >> SMALL_PAGE_LOG2;
        let class = (block % k::PPU_DERAT_CLASSES as u64) as usize;
        self.uses[class] = self.uses[class].wrapping_add(1);
        let mode = self.context.mode;
        let hit = self.ways[class].iter().position(|&w| {
            matches!(w, Way::Own { block: b, context, .. } if b == block && context.mode == mode)
        });
        let way = hit.unwrap_or(self.next[class]);
        if hit.is_none() {
            self.ways[class][way] = Way::Own {
                block,
                context: self.context,
                cancelled: false,
            };
        }
        self.next[class] = 1 - way;
        (class, way, hit.is_some())
    }
}

#[cfg(test)]
#[path = "tests/erat_invalidate_tests.rs"]
mod erat_invalidate_tests;

#[cfg(test)]
#[path = "tests/erat_share_tests.rs"]
mod erat_share_tests;
