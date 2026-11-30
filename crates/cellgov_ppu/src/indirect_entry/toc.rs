//! The TOCs that r2 can hold on each word, from the function descriptors
//! and the functions that reach the word.

use std::collections::{BTreeMap, BTreeSet};

use super::bound::FileSegment;
use super::constants::{never_falls_through, sets_srr_target, Value};
use crate::caller_census::written_gprs;
use crate::hypercall_cfg::{branch_target, direct_reach, next_words, Code};
use crate::instruction::PpuInstruction;
use crate::local_cfg::falls_through;

/// The TOCs that the function descriptors in `files` give each word of
/// `code` that they name as a function's first word.
///
/// A descriptor counts only when its environment is zero, as each LV2
/// descriptor's is. Data that only looks like a descriptor also counts,
/// because the scan cannot tell it from a descriptor. An extra TOC can
/// only add words to the bound.
///
/// [OFW-4.93 lv2_kernel a:0x80000000002765e4-0x8000000000276600] A call through a descriptor loads LR from its first doubleword and r2 from its second.
pub(super) fn function_tocs(
    files: &[FileSegment<'_>],
    code: &Code,
) -> BTreeMap<u64, BTreeSet<u64>> {
    let mut tocs: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for [entry, toc, environment] in files.iter().flat_map(FileSegment::descriptors) {
        if environment == 0 && code.holds(entry) {
            tocs.entry(entry).or_default().insert(toc);
        }
    }
    tocs
}

/// The TOCs that r2 can hold on one word, from the functions that reach
/// it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FunctionToc {
    /// No function that a descriptor names reaches the word.
    Outside,
    /// Each function that reaches the word has this TOC.
    Toc(u64),
    /// Functions with two different TOCs reach the word, so r2 can hold
    /// each TOC that a descriptor gives.
    Every,
}

impl FunctionToc {
    /// The TOC of a word that the functions of `self` and of `other`
    /// reach.
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Outside, toc) | (toc, Self::Outside) => toc,
            (Self::Toc(one), Self::Toc(other)) if one == other => self,
            _ => Self::Every,
        }
    }
}

/// The TOCs that r2 can hold on one word, and whether r2 can hold a value
/// that a word of a function wrote there.
///
/// A word that writes r2 can leave any value there, such as the MSR that
/// an `mfmsr` gives. So the TOC of a function reaches a word only on a
/// path with no such word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WordToc {
    /// The TOCs that the paths with no word that writes r2 bring.
    pub(super) toc: FunctionToc,
    /// Whether a path of a function brings a value that a word wrote into
    /// r2, as [`FunctionSteps::writes_r2`] gives it.
    pub(super) written: bool,
}

impl WordToc {
    /// The TOC of a word that no function reaches.
    const OUTSIDE: Self = Self {
        toc: FunctionToc::Outside,
        written: false,
    };

    /// The TOC of a word that only paths with a word that writes r2
    /// reach.
    const WRITTEN: Self = Self {
        toc: FunctionToc::Outside,
        written: true,
    };

    /// The TOC of a word that the paths of `self` and of `other` reach.
    fn join(self, other: Self) -> Self {
        Self {
            toc: self.toc.join(other.toc),
            written: self.written || other.written,
        }
    }

    /// The constants that r2 can hold on a word with this TOC.
    ///
    /// `path` holds the constants of r2 that the scan keeps on the paths
    /// to the word: on one straight-line path, or on the paths that join
    /// at a branch target. `None` says that the scan keeps no constant of
    /// r2 there. `every` holds each TOC that a descriptor gives.
    ///
    /// The result holds these constants:
    /// - the constants of `path`;
    /// - the TOCs of [`Self::toc`].
    ///
    /// A `path` of `None` on a word that [`Self::written`] marks gives
    /// `None`, because r2 can hold the value that a word wrote.
    pub(super) fn in_r2(self, path: Option<Value>, every: &Value) -> Option<Value> {
        let tocs = match self.toc {
            FunctionToc::Outside => return path,
            FunctionToc::Toc(toc) => Value::One(toc),
            FunctionToc::Every => every.clone(),
        };
        match path {
            Some(path) => Some(path.union(&tocs)),
            None if self.written => None,
            None => Some(tocs),
        }
    }
}

/// The [`WordToc`] of each word of the code, in one vector for each code
/// segment.
#[derive(Debug)]
pub(super) struct WordTocs {
    segments: Vec<(u64, Vec<WordToc>)>,
}

impl WordTocs {
    fn new(code: &Code) -> Self {
        Self {
            segments: code
                .segments()
                .iter()
                .map(|segment| (segment.vaddr, vec![WordToc::OUTSIDE; segment.words.len()]))
                .collect(),
        }
    }

    /// The TOC of each word of the code segment at `index`.
    pub(super) fn segment(&self, index: usize) -> &[WordToc] {
        &self.segments[index].1
    }

    /// The TOC that each segment keeps for its word at `address`.
    fn at(&mut self, address: u64) -> impl Iterator<Item = &mut WordToc> + '_ {
        self.segments.iter_mut().filter_map(move |(vaddr, tocs)| {
            let offset = address.checked_sub(*vaddr)?;
            if offset % 4 != 0 {
                return None;
            }
            tocs.get_mut(usize::try_from(offset / 4).ok()?)
        })
    }

    /// The TOC of the word at `address`.
    fn get(&mut self, address: u64) -> WordToc {
        self.at(address)
            .fold(WordToc::OUTSIDE, |toc, known| toc.join(*known))
    }

    /// Joins `toc` into the word at `address`, and returns whether the
    /// word's TOC changed.
    fn join(&mut self, address: u64, toc: WordToc) -> bool {
        let mut changed = false;
        for known in self.at(address) {
            let joined = known.join(toc);
            changed |= joined != *known;
            *known = joined;
        }
        changed
    }
}

/// The TOC of each word of the code that is in a function that a
/// descriptor names.
///
/// The words of a function are the words that control can reach from
/// its first word with the steps of [`FunctionSteps`]. The steps also
/// enter the first word of another function. So a word in the middle of
/// a function keeps that function's TOC when a descriptor names it.
///
/// The walk errs wide: a word that gets a TOC in error can only add
/// words to the bound. An indirect branch reaches each named word, so
/// the walk continues as the named words grow.
///
/// A word that writes r2 passes no TOC to its steps, and marks them as
/// [`WordToc::written`] holds it. An indirect branch carries its TOCs and
/// its mark to each named word, because r2 at its target is r2 at the
/// branch.
///
/// The bound names the first word of each function that a descriptor
/// names. So each word that the walk steps is a step from a named word.
/// Each such word has the carried mark, and has the carried TOCs on a
/// path from the named word with no word that writes r2. A return point
/// has r2 of its call. When the walk steps the called routine, the
/// return point also has the mark that each `blr` of the routine brings.
///
/// The return point of a call through LR or CTR, or to an address that
/// the code does not hold, gets the mark. The walk need not step the
/// routine there, and that routine can write r2.
///
/// Control can leave the held code at a word that the walk steps:
/// - a step to an address that no segment holds;
/// - an indirect branch or a switch to such an address, which the bound
///   reports with [`Self::leave`].
///
/// The code there can write r2. It comes back to the held code in one of
/// two ways:
/// - through a named word, as an indirect branch does;
/// - through LR, to the return point of a call that the walk stepped.
///
/// So each return point that the walk steps gets the mark.
///
/// [PPC-Book1 p:25 s:2.4] `bclr` reaches LR0:61 || 0b00, and `bcctr` reaches CTR0:61 || 0b00.
pub(super) struct FunctionWords<'a> {
    code: &'a Code,
    pub(super) tocs: WordTocs,
    /// The words whose TOC changed and whose steps the walk has not
    /// taken since.
    pending: Vec<u64>,
    /// The join of the [`WordToc`] of each indirect branch that the walk
    /// reached.
    indirect: WordToc,
    /// The named words that already have [`Self::indirect`].
    carried: BTreeSet<u64>,
    /// The join of the [`WordToc`] that each way out of the held code
    /// brings, with the mark.
    left: WordToc,
    /// The return point of each call that the walk stepped.
    returns: BTreeSet<u64>,
}

impl<'a> FunctionWords<'a> {
    /// The walk before its first step, with the TOCs that `functions`
    /// gives each function's first word.
    pub(super) fn new(code: &'a Code, functions: &BTreeMap<u64, BTreeSet<u64>>) -> Self {
        let mut tocs = WordTocs::new(code);
        for (&first, first_tocs) in functions {
            for &toc in first_tocs {
                tocs.join(
                    first,
                    WordToc {
                        toc: FunctionToc::Toc(toc),
                        written: false,
                    },
                );
            }
        }
        Self {
            code,
            tocs,
            pending: functions.keys().copied().collect(),
            indirect: WordToc::OUTSIDE,
            carried: BTreeSet::new(),
            left: WordToc::OUTSIDE,
            returns: BTreeSet::new(),
        }
    }

    /// Walks the steps from each word whose TOC changed, with an
    /// indirect branch that reaches each word of `named`.
    pub(super) fn grow(&mut self, named: &BTreeSet<u64>) {
        self.carry(named);
        while let Some(at) = self.pending.pop() {
            let toc = self.tocs.get(at);
            let code = self.code;
            for raw in code.words_at(at) {
                let steps = FunctionSteps::of(at, raw);
                self.step_from(at, &steps, toc);
                if steps.indirect && self.indirect.join(toc) != self.indirect {
                    self.indirect = self.indirect.join(toc);
                    self.carried.clear();
                    self.carry(named);
                }
            }
        }
    }

    /// Steps from the word at `at`, which has `toc`, along each step of
    /// `steps` except an indirect branch.
    fn step_from(&mut self, at: u64, steps: &FunctionSteps, toc: WordToc) {
        let stepped = if steps.writes_r2 {
            WordToc::WRITTEN
        } else {
            toc
        };
        let targets: Vec<u64> = steps
            .target
            .into_iter()
            .flat_map(|target| direct_reach(at, target))
            .collect();
        for next in next_words(at).filter(|_| steps.next) {
            self.step(next, stepped);
            if steps.links {
                self.return_point(next, &targets);
            }
        }
        for &target in &targets {
            self.step(target, stepped);
        }
    }

    /// Records `next` as the return point of a call to `targets`, and
    /// gives it the TOC that the call can leave there.
    ///
    /// The TOC is [`Self::left`] and, when the call can go to a word that
    /// no segment holds or the targets are not known, the mark of a word
    /// that wrote r2.
    fn return_point(&mut self, next: u64, targets: &[u64]) {
        self.returns.insert(next);
        self.reach(next, self.left);
        if targets.is_empty() || targets.iter().any(|&to| !self.code.holds(to)) {
            self.reach(next, WordToc::WRITTEN);
        }
    }

    /// Gives the mark to each return point that the walk steps, because
    /// an indirect branch or a switch can leave the held code.
    ///
    /// Returns whether [`Self::left`] changed. The next call to
    /// [`Self::grow`] then walks the steps from those return points.
    pub(super) fn leave(&mut self) -> bool {
        let before = self.left;
        self.leave_with(WordToc::WRITTEN);
        self.left != before
    }

    /// Steps to the word at `address` with `toc`.
    ///
    /// When no segment holds the address, the step goes to each word at
    /// its real address, and control leaves the held code. A branch with
    /// MSR\[IR\] at 1 does not go to that real address.
    fn step(&mut self, address: u64, toc: WordToc) {
        let code = self.code;
        if code.holds(address) {
            self.reach(address, toc);
            return;
        }
        for alias in code.real_aliases(address) {
            self.reach(alias, toc);
        }
        self.leave_with(WordToc {
            written: true,
            ..toc
        });
    }

    /// Joins `toc` into [`Self::left`], and gives the join to each word
    /// of [`Self::returns`] when it changed.
    fn leave_with(&mut self, toc: WordToc) {
        let joined = self.left.join(toc);
        if joined == self.left {
            return;
        }
        self.left = joined;
        let returns: Vec<u64> = self.returns.iter().copied().collect();
        for word in returns {
            self.reach(word, joined);
        }
    }

    /// Gives [`Self::indirect`] to each word of `named` that does not
    /// have it yet.
    fn carry(&mut self, named: &BTreeSet<u64>) {
        if self.indirect == WordToc::OUTSIDE {
            return;
        }
        let carried = self.indirect;
        for &word in named {
            if self.carried.insert(word) {
                self.reach(word, carried);
            }
        }
    }

    /// Joins `toc` into the word at `address`.
    fn reach(&mut self, address: u64, toc: WordToc) {
        if self.tocs.join(address, toc) {
            self.pending.push(address);
        }
    }
}

/// The steps that control can take from one word, and whether the word
/// can write r2.
///
/// A direct branch that links steps to its target and to the next word,
/// where the call returns. The target gets the TOC of its caller, as
/// well as its own TOC when it is the first word of a function.
///
/// An `rfid` or an `hrfid` is an indirect branch, because it goes to the
/// address in SRR0 or HSRR0 and leaves r2 as it is.
///
/// [PPC-Book1 p:24 s:2.4] The registers that a branch can alter are CTR and LR, so r2 at the target of a call is r2 at the call.
/// [PPC-Book3 p:13 s:2.3] `rfid` sets MSR\[IR\] to SRR1\[IR\] | SRR1\[PR\] and fetches the next instruction from SRR0.
/// [PPC-Book3 p:13 s:2.3] `hrfid` sets NIA to HSRR0 0:61 || 0b00 and takes the new MSR from HSRR1.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct FunctionSteps {
    /// Control can go to the next word.
    next: bool,
    /// The target of a direct branch.
    pub(super) target: Option<u64>,
    /// The word is an indirect branch that does not link.
    indirect: bool,
    /// The word is a branch that links, so the next word is a return
    /// point.
    links: bool,
    /// The word can write r2, so r2 on its steps need not hold a TOC.
    writes_r2: bool,
}

impl FunctionSteps {
    /// The steps from the word `raw` at `address`.
    ///
    /// A word that does not decode can cause an exception that a handler
    /// emulates, so control can go to the next word. The handler can
    /// write r2 as the word it emulates does.
    pub(super) fn of(address: u64, raw: u32) -> Self {
        let Ok(decoded) = crate::decode::decode(raw) else {
            return Self {
                writes_r2: true,
                ..Self::to_next(true)
            };
        };
        let direct = |displacement: i64, aa: bool| Some(branch_target(address, displacement, aa));
        match decoded {
            PpuInstruction::B { offset, aa, link } => Self {
                next: link,
                target: direct(i64::from(offset), aa),
                indirect: false,
                links: link,
                writes_r2: false,
            },
            PpuInstruction::Bc {
                bo,
                offset,
                aa,
                link,
                ..
            } => Self {
                next: falls_through(bo, link),
                target: direct(i64::from(offset), aa),
                indirect: false,
                links: link,
                writes_r2: false,
            },
            PpuInstruction::Bclr { bo, link, .. } | PpuInstruction::Bcctr { bo, link, .. } => {
                Self {
                    next: falls_through(bo, link),
                    target: None,
                    indirect: !link,
                    links: link,
                    writes_r2: false,
                }
            }
            PpuInstruction::PpePrivileged { raw } if sets_srr_target(raw) => Self {
                indirect: true,
                ..Self::to_next(false)
            },
            _ => Self {
                writes_r2: written_gprs(&decoded) & (1 << 2) != 0 && !keeps_r2(&decoded),
                ..Self::to_next(!never_falls_through(&decoded))
            },
        }
    }

    /// The steps of a word that is not a branch and writes no GPR.
    fn to_next(next: bool) -> Self {
        Self {
            next,
            target: None,
            indirect: false,
            links: false,
            writes_r2: false,
        }
    }
}

/// Whether `decoded` is `or r2,r2,r2`, which leaves r2 as it was.
///
/// The word is the hint for medium priority, so code that waits on a lock
/// can run it with the TOC in r2.
///
/// [PPC-Book1 p:65 s:3.3.11] `or Rx,Rx,Rx` with Rx = 2 is the hint for medium priority.
/// [PPC-Book1 p:67 s:3.3.11] `or` ORs RS with RB and places the result into RA.
fn keeps_r2(decoded: &PpuInstruction) -> bool {
    matches!(
        decoded,
        PpuInstruction::Or {
            ra: 2,
            rs: 2,
            rb: 2,
            ..
        }
    )
}
