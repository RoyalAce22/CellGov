//! A set of stack slots that stays small when moves of r1 shift it.

use std::ops::Range;
use std::rc::Rc;

/// A stack slot: the offset from r1 of its first byte, and its width in
/// bytes.
pub(super) type Slot = (i64, u8);

/// The distance in bytes between the offsets of two neighbour slots of
/// one [`Run`].
const STRIDE: i64 = 16;

/// The slots of one width whose offsets are `residue` plus [`STRIDE`]
/// times each number of `start..end`.
///
/// The derived order sorts the runs of one width and residue together,
/// by their first number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Run {
    width: u8,
    /// The offset of each slot modulo [`STRIDE`], from 0 up.
    residue: i64,
    start: i64,
    end: i64,
}

impl Run {
    /// The run that holds only `slot`.
    fn of((offset, width): Slot) -> Self {
        let start = offset.div_euclid(STRIDE);
        Self {
            width,
            residue: offset.rem_euclid(STRIDE),
            start,
            end: start + 1,
        }
    }

    /// Whether `other` holds slots of the same width and residue.
    fn same_class(&self, other: &Self) -> bool {
        self.width == other.width && self.residue == other.residue
    }

    /// The numbers of the slots of this width and residue whose offsets
    /// lie in `reach`.
    fn in_reach(&self, reach: &Range<i64>) -> Range<i64> {
        let first = (reach.start - self.residue + STRIDE - 1).div_euclid(STRIDE);
        let after = (reach.end - 1 - self.residue).div_euclid(STRIDE) + 1;
        first..after
    }

    /// The numbers of the slots of this run whose first byte lies in
    /// `low..=high`.
    fn numbers(&self, low: i64, high: i64) -> Range<i64> {
        let first = (low - self.residue + STRIDE - 1).div_euclid(STRIDE);
        let after = (high - self.residue).div_euclid(STRIDE) + 1;
        first.max(self.start)..after.min(self.end)
    }
}

/// A set of stack slots.
///
/// The set keeps the slots of one width whose offsets differ by multiples
/// of [`STRIDE`] as runs. So when moves of r1 by multiples of [`STRIDE`]
/// build a set from a few slots, the set holds a few runs. Clones of a
/// set share its runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SlotSet(Option<Rc<Vec<Run>>>);

impl SlotSet {
    /// The set that holds each slot of `slots`.
    pub(super) fn of(slots: impl IntoIterator<Item = Slot>) -> Self {
        Self::from_runs(slots.into_iter().map(Run::of).collect())
    }

    /// The set that holds each slot of each run of `runs`.
    ///
    /// The set sorts the runs, and merges two runs of one width and
    /// residue that overlap or touch. So two sets that hold the same slots
    /// hold equal runs.
    fn from_runs(mut runs: Vec<Run>) -> Self {
        runs.retain(|run| run.start < run.end);
        runs.sort_unstable();
        let mut merged: Vec<Run> = Vec::with_capacity(runs.len());
        for run in runs {
            match merged.last_mut() {
                Some(last) if last.same_class(&run) && run.start <= last.end => {
                    last.end = last.end.max(run.end);
                }
                _ => merged.push(run),
            }
        }
        merged.shrink_to_fit();
        Self((!merged.is_empty()).then(|| Rc::new(merged)))
    }

    fn runs(&self) -> &[Run] {
        self.0.as_deref().map_or(&[], Vec::as_slice)
    }

    pub(super) fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// Whether `self` and `other` share their runs.
    pub(super) fn shares(&self, other: &Self) -> bool {
        matches!((&self.0, &other.0), (Some(one), Some(two)) if Rc::ptr_eq(one, two))
    }

    /// Whether one run of the set holds each slot of `run`.
    ///
    /// The runs of one width and residue do not overlap or touch, so a
    /// run that the set holds lies in one run of the set.
    fn covers(&self, run: &Run) -> bool {
        let runs = self.runs();
        let index = runs.partition_point(|held| {
            (held.width, held.residue, held.start) <= (run.width, run.residue, run.start)
        });
        index
            .checked_sub(1)
            .is_some_and(|index| runs[index].same_class(run) && run.end <= runs[index].end)
    }

    /// Whether `other` holds each slot of `self`.
    pub(super) fn is_subset(&self, other: &Self) -> bool {
        self.runs().iter().all(|run| other.covers(run))
    }

    /// Joins `other` into `self`, and returns whether `self` changed.
    ///
    /// When `other` holds each slot of `self` and one or more other slots,
    /// `self` shares the runs of `other`.
    pub(super) fn join(&mut self, other: &Self) -> bool {
        if other.is_empty() || self.shares(other) || other.is_subset(self) {
            return false;
        }
        *self = if self.is_subset(other) {
            other.clone()
        } else {
            Self::from_runs([self.runs(), other.runs()].concat())
        };
        true
    }

    /// The set that holds each slot of `self` and of `other`, with each
    /// width and residue that grows widened.
    ///
    /// A width and residue that `self` does not hold takes the slots of
    /// `other` unchanged. A width and residue that `self` holds and that
    /// grows becomes one run:
    /// - from its lowest slot of the two sets to its highest;
    /// - with each end that moves outward taken to the end of `reach`.
    ///
    /// So each width and residue grows at most four times while its slots
    /// lie in `reach`. Each slot past the end of `reach` can add one more
    /// growth.
    pub(super) fn widened(&self, other: &Self, reach: &Range<i64>) -> Self {
        let mut joined = self.clone();
        if !joined.join(other) {
            return joined;
        }
        let mut runs = Vec::with_capacity(joined.runs().len());
        for class in joined.runs().chunk_by(|one, two| one.same_class(two)) {
            let held: Vec<Run> = self
                .runs()
                .iter()
                .filter(|run| run.same_class(&class[0]))
                .copied()
                .collect();
            let (Some(low), Some(high)) = (held.first(), held.last()) else {
                runs.extend_from_slice(class);
                continue;
            };
            if held == class {
                runs.extend_from_slice(class);
                continue;
            }
            let mut start = class[0].start;
            let mut end = class[class.len() - 1].end;
            let numbers = low.in_reach(reach);
            if start < low.start {
                start = start.min(numbers.start);
            }
            if end > high.end {
                end = end.max(numbers.end);
            }
            runs.push(Run {
                start,
                end,
                ..class[0]
            });
        }
        Self::from_runs(runs)
    }

    pub(super) fn insert(&mut self, slot: Slot) {
        self.join(&Self::of([slot]));
    }

    /// Whether a slot of the set holds a byte of `offset..end`.
    pub(super) fn overlaps(&self, offset: i64, end: i64) -> bool {
        self.runs().iter().any(|run| {
            let numbers = run.numbers(offset - i64::from(run.width) + 1, end - 1);
            numbers.start < numbers.end
        })
    }

    /// The set without each slot whose bytes all lie in `offset..end`.
    pub(super) fn without_inside(&self, offset: i64, end: i64) -> Self {
        let mut cut = false;
        let mut runs = Vec::with_capacity(self.runs().len() + 1);
        for run in self.runs() {
            let inside = run.numbers(offset, end - i64::from(run.width));
            if inside.start >= inside.end {
                runs.push(*run);
                continue;
            }
            cut = true;
            runs.push(Run {
                end: inside.start,
                ..*run
            });
            runs.push(Run {
                start: inside.end,
                ..*run
            });
        }
        if cut {
            Self::from_runs(runs)
        } else {
            self.clone()
        }
    }

    /// The set that holds each byte of `reach` as a slot of width 1.
    pub(super) fn bytes(reach: &Range<i64>) -> Self {
        let runs = (0..STRIDE)
            .map(|residue| {
                let run = Run {
                    width: 1,
                    residue,
                    start: 0,
                    end: 0,
                };
                let numbers = run.in_reach(reach);
                Run {
                    start: numbers.start,
                    end: numbers.end,
                    ..run
                }
            })
            .collect();
        Self::from_runs(runs)
    }

    /// The set after r1 moves by `by`, with each slot that leaves `reach`
    /// kept at the end of `reach` that it leaves by.
    ///
    /// A run that holds a slot past an end of `reach`, or the last slot of
    /// its width and residue at that end, holds each slot from there to
    /// that end after the move. So the set keeps a slot that a move takes
    /// past an end, and a later move back finds it there.
    pub(super) fn moved_open(&self, by: i64, reach: &Range<i64>) -> Self {
        let stride = i128::from(STRIDE);
        let runs = self.runs().iter().filter_map(|run| {
            let held = run.in_reach(reach);
            let first = i128::from(run.residue) + stride * i128::from(run.start) - i128::from(by);
            let mut start = first.div_euclid(stride);
            let mut end = start + i128::from(run.end - run.start);
            let residue = first.rem_euclid(stride);
            let low = (i128::from(reach.start) - residue + stride - 1).div_euclid(stride);
            let after = (i128::from(reach.end) - 1 - residue).div_euclid(stride) + 1;
            if run.start <= held.start || start < low {
                start = low;
                end = end.max(low + 1);
            }
            if run.end >= held.end || end > after {
                end = after;
                start = start.min(after - 1);
            }
            Some(Run {
                width: run.width,
                residue: i64::try_from(residue).ok()?,
                start: i64::try_from(start.max(low)).ok()?,
                end: i64::try_from(end.min(after)).ok()?,
            })
        });
        Self::from_runs(runs.collect())
    }
}

#[cfg(test)]
impl SlotSet {
    pub(super) fn contains(&self, slot: Slot) -> bool {
        self.covers(&Run::of(slot))
    }

    /// Each slot of the set, in the order of its runs.
    pub(super) fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        self.runs().iter().flat_map(|run| {
            (run.start..run.end).map(|number| (run.residue + STRIDE * number, run.width))
        })
    }

    pub(super) fn run_count(&self) -> usize {
        self.runs().len()
    }

    pub(super) fn len(&self) -> usize {
        self.runs()
            .iter()
            .map(|run| usize::try_from(run.end - run.start).unwrap_or(usize::MAX))
            .sum()
    }
}

#[cfg(test)]
#[path = "../tests/indirect_entry_slot_set_tests.rs"]
mod tests;
