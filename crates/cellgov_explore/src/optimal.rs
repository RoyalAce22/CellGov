//! Optimal DPOR: source sets and wakeup trees
//! [Abdulla2017 p:42:24 s:Algorithm 2].
//!
//! The search runs one execution to a maximal sequence, reads its
//! races, and puts the sequence that reverses each race into the wakeup
//! tree at the prefix before the earlier event. The next execution
//! takes the least branch a tree holds. A sleep set carries the units
//! already explored from a prefix [Godefroid1996 p:72 s:5.1];
//! [`crate::wakeup`] says how the tree keeps it from blocking. Each
//! maximal execution stands for one equivalence class
//! [Abdulla2017 p:42:30 s:Theorem 7.11], the executions that differ
//! only in the order of adjacent independent events
//! [Mazurkiewicz1977 p:4 s:1].

use crate::classify::{BaselineRun, ExplorationResult, ScheduleRecord};
use crate::config::ExplorationConfig;
use crate::decision::{DecisionLog, DecisionPoint};
use crate::dependency::StepFootprint;
use crate::execution::Execution;
use crate::prescribed::PrescribedScheduler;
use crate::util::{
    classify_iteration, post_commit_stop, AlternateIteration, StopClass, StopReason,
};
use crate::wakeup::{initials, SeqEvent, WakeupTree};
use cellgov_core::{FirstInvariantBreak, Runtime, RuntimeSnapshot};
use cellgov_event::UnitId;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

/// What one execution of the search produced.
struct Run {
    log: DecisionLog,
    hash: u64,
    invariant_break: Option<FirstInvariantBreak>,
    /// The MFC exception the execution leaves at a drain, read before the
    /// next restore clears it.
    mfc_exception: Option<String>,
    /// Unit chosen at the backtrack depth.
    ///
    /// Capture it before frame truncation so a refused step still has a schedule record.
    alternate_choice: Option<UnitId>,
    dropped: Drops,
}

/// Dropped wakeup-tree branches grouped by where the search dropped them.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Drops {
    /// [`choose`] met a branch whose head cannot run at the depth
    /// holding it.
    by_choose: usize,
    /// A warp depth met an inherited branch, and the warp woke a
    /// different unit ([`Frame::warp_woke`]).
    at_warp: usize,
    at_warp_visits: usize,
}

impl Drops {
    /// Sequences dropped at either site, one per sequence per frame
    /// ([`Frame::dropped`]).
    fn total(self) -> usize {
        self.by_choose + self.at_warp
    }

    fn add(&mut self, other: Self) {
        self.by_choose += other.by_choose;
        self.at_warp += other.at_warp;
        self.at_warp_visits += other.at_warp_visits;
    }
}

/// The search's state at one depth of the execution it runs.
///
/// The prefix this frame belongs to is the units chosen at every
/// shallower depth.
struct Frame {
    /// Unit this execution ran at this depth.
    chosen: UnitId,
    /// Units already explored from this prefix, each with the step it
    /// took [Abdulla2017 p:42:24 s:Algorithm 2 line 21].
    ///
    /// The step travels with the entry so [`inherit`] can test it at a
    /// depth where the unit never runs.
    sleep: BTreeMap<UnitId, StepFootprint>,
    /// Sequences the search still owes from this prefix.
    wut: WakeupTree,
    /// Footprint each unit produced when the search ran it from this
    /// prefix, which is what the independence test at line 17 reads.
    footprints: BTreeMap<UnitId, StepFootprint>,
    /// Sequences already dropped at this frame.
    ///
    /// A replay of this prefix reaches the same state, so a sequence that failed once
    /// stays undeliverable.
    dropped: BTreeSet<Vec<UnitId>>,
    /// Units a warp made runnable at this depth.
    ///
    /// Every replay reaches the same warp and can prescribe a unit from this set for
    /// the scheduler call after the warp.
    warp_woke: Vec<UnitId>,
}

impl Frame {
    fn push_at(frames: &mut Vec<Frame>, depth: usize, chosen: UnitId) {
        if depth != frames.len() {
            return;
        }
        let (sleep, wut) = inherit(frames);
        frames.push(Frame {
            chosen,
            sleep,
            wut,
            footprints: BTreeMap::new(),
            dropped: BTreeSet::new(),
            warp_woke: Vec::new(),
        });
    }

    /// What a drop of the branch through `head`, with `below` under it,
    /// costs the reversal count: one per sequence the branch carried
    /// that no sequence this frame already lost covers.
    ///
    /// A lost sequence covers:
    ///
    /// - itself;
    /// - every extension of it;
    /// - every prefix of it.
    ///
    /// This uses the leaf rule of [`WakeupTree::insert`].
    fn drop_cost(&mut self, head: UnitId, below: &WakeupTree) -> usize {
        let mut sequences = below.sequences();
        if sequences.is_empty() {
            sequences.push(Vec::new());
        }
        let mut cost = 0usize;
        for mut tail in sequences {
            tail.insert(0, head);
            let covered = self
                .dropped
                .iter()
                .any(|lost| lost.starts_with(&tail) || tail.starts_with(lost));
            if !covered {
                self.dropped.insert(tail);
                cost += 1;
            }
        }
        cost
    }
}

/// Why one execution of the search stopped.
enum Halt {
    /// The execution reached a maximal sequence or a bound.
    Stopped(StopReason),
    /// The search already explored every runnable unit from this
    /// prefix, so the run explored no class
    /// [Abdulla2017 p:42:30 s:Definition 7.12].
    SleepBlocked,
}

/// Run optimal DPOR on a workload.
///
/// The search calls `make_runtime` once, snapshots the runtime it
/// returns, and restores that snapshot per execution. A driver that
/// already holds the runtime hands it over as `move || rt`.
pub fn explore_optimal<F>(make_runtime: F, config: &ExplorationConfig) -> ExplorationResult
where
    F: FnOnce() -> Runtime,
{
    explore_optimal_observed(make_runtime, config, |_, _| {})
}

/// Run [`explore_optimal`] and pass each recorded execution's runtime to `observe`.
///
/// The callback runs in record order and receives `true` for the baseline. Capture
/// per-schedule memory before the next restore.
pub fn explore_optimal_observed<F, O>(
    make_runtime: F,
    config: &ExplorationConfig,
    observe: O,
) -> ExplorationResult
where
    F: FnOnce() -> Runtime,
    O: FnMut(&Runtime, bool),
{
    search(make_runtime, config, observe).0
}

/// [`explore_optimal_observed`] beside the site each dropped branch
/// came from ([`Drops`]).
fn search<F, O>(
    make_runtime: F,
    config: &ExplorationConfig,
    mut observe: O,
) -> (ExplorationResult, Drops)
where
    F: FnOnce() -> Runtime,
    O: FnMut(&Runtime, bool),
{
    let mut rt = make_runtime();
    let start = rt.snapshot();
    let mut frames: Vec<Frame> = Vec::new();
    let mut tally = Tally::default();
    let mut resume: Option<usize> = None;

    loop {
        let (mut run, halt) = run_one(&mut rt, &start, &mut frames, resume, config);
        let branch_step = resume;
        tally.absorb(&mut run);

        match halt {
            Halt::SleepBlocked => tally.sleep_blocked += 1,
            Halt::Stopped(stop) => {
                let truncated = stop.is_truncated();
                observe(&rt, branch_step.is_none());
                tally.record_stop(stop, branch_step, &run);
                if !truncated {
                    detect_races(&run.log, &mut frames);
                }
            }
        }

        if tally.schedules.len() >= config.max_schedules {
            tally.bounds_hit = true;
            break;
        }
        match backtrack(&mut frames) {
            Some(depth) => resume = Some(depth),
            None => break,
        }
    }

    let Tally {
        schedules,
        baseline,
        baseline_branching,
        first_invariant_break,
        first_mfc_exception,
        bounds_hit,
        truncated_runs,
        refused_runs,
        sleep_blocked,
        dropped,
    } = tally;
    let baseline = baseline.expect("the first execution is the baseline");
    let found_divergence = schedules
        .iter()
        .any(|record| !record.truncated && record.memory_hash != baseline.hash);
    let mut iter = AlternateIteration {
        schedules,
        bounds_hit,
        found_divergence,
        schedules_pruned: sleep_blocked,
        schedules_truncated: truncated_runs,
        schedules_refused: refused_runs,
    };
    if baseline.stop.is_truncated() {
        iter.mark_baseline_truncated();
    }
    // Sleep-set blocks leave the class count unchanged.
    let complete = !iter.bounds_hit && !baseline.stop.is_truncated() && dropped.total() == 0;
    let classes = iter.schedules.len().saturating_add(1);
    let mut result = classify_iteration(iter, baseline, baseline_branching, first_invariant_break);
    result.classes_explored = complete.then_some(classes);
    result.reversals_dropped = dropped.total();
    result.first_mfc_exception = first_mfc_exception;
    (result, dropped)
}

#[derive(Default)]
struct Tally {
    schedules: Vec<ScheduleRecord>,
    baseline: Option<BaselineRun>,
    baseline_branching: usize,
    first_invariant_break: Option<FirstInvariantBreak>,
    first_mfc_exception: Option<String>,
    bounds_hit: bool,
    truncated_runs: usize,
    refused_runs: usize,
    sleep_blocked: usize,
    dropped: Drops,
}

impl Tally {
    /// Take the drops and the first-seen diagnostics of `run`.
    fn absorb(&mut self, run: &mut Run) {
        self.dropped.add(run.dropped);
        if self.first_invariant_break.is_none() {
            self.first_invariant_break = run.invariant_break.take();
        }
        if self.first_mfc_exception.is_none() {
            self.first_mfc_exception = run.mfc_exception.take();
        }
    }

    /// Record an execution that stopped, truncated or not. A missing `branch_step`
    /// identifies the baseline.
    fn record_stop(&mut self, stop: StopReason, branch_step: Option<usize>, run: &Run) {
        let truncated = stop.is_truncated();
        if truncated {
            self.bounds_hit = true;
        }
        let Some(step) = branch_step else {
            self.baseline_branching = run.log.branching_count();
            self.baseline = Some(BaselineRun {
                hash: run.hash,
                steps: run.log.len(),
                stop,
            });
            return;
        };
        let unit = run
            .alternate_choice
            .expect("a resumed execution names the unit it re-decided with");
        if truncated {
            self.truncated_runs += 1;
            if stop.class() == StopClass::Refusal {
                self.refused_runs += 1;
            }
        }
        self.schedules.push(ScheduleRecord {
            branch_step: step,
            alternate_choice: unit,
            memory_hash: run.hash,
            stop,
            truncated,
        });
    }
}

/// Run one execution and extend `frames` past the prefix they already
/// fix [Abdulla2017 p:42:24 s:Algorithm 2 lines 8-19].
fn run_one(
    rt: &mut Runtime,
    start: &RuntimeSnapshot,
    frames: &mut Vec<Frame>,
    resume: Option<usize>,
    config: &ExplorationConfig,
) -> (Run, Halt) {
    let fixed = resume.unwrap_or(0);
    rt.restore_into(start);
    let mut log = DecisionLog::new();
    let mut depth = 0usize;
    let mut dropped = Drops::default();
    let halt = loop {
        if rt.has_pending_child_init() {
            break Halt::Stopped(StopReason::ChildInitUnserved);
        }
        let at_cap = depth >= config.max_steps_per_run;
        if at_cap && rt.can_take_another_step() {
            break Halt::Stopped(StopReason::StepBound);
        }
        // Use lowest-clock order so the first choice matches the default scheduler.
        let mut runnable: Vec<UnitId> = rt.registry().runnable_ids().collect();
        runnable.sort_by_key(|&unit| (rt.registry().clock(unit), unit));
        let deciding = deciding_set(frames, depth, &runnable);
        if !deciding.is_empty() && depth >= fixed {
            Frame::push_at(frames, depth, deciding[0]);
            match choose(&mut frames[depth], &deciding, &mut dropped.by_choose) {
                Some(unit) => frames[depth].chosen = unit,
                None => break Halt::SleepBlocked,
            }
        }
        if deciding.is_empty() {
            rt.set_scheduler(cellgov_core::LowestClockScheduler::new());
        } else {
            // The scheduler keeps this prescribed choice for the call after the warp.
            rt.set_scheduler(PrescribedScheduler::single_choice(frames[depth].chosen));
        }
        let mut step = match rt.step() {
            Ok(step) => step,
            Err(e) => break Halt::Stopped(StopReason::from_step_error(e)),
        };
        // A step past the cap means the availability predicate disagrees with
        // `Runtime::step`.
        debug_assert!(
            !at_cap,
            "the cap was reached, the predicate saw no step left, and one ran",
        );
        if runnable.is_empty() {
            Frame::push_at(frames, depth, step.unit);
            let woke = step.runnable.clone();
            reconcile_warp_frame(&mut frames[depth], step.unit, woke, &mut dropped);
        }
        let chosen_from = step.runnable.clone();
        let chosen = frames[depth].chosen;
        let mut footprint =
            StepFootprint::from_step(step.unit, step.result.yield_reason, &step.effects);
        if let Err(e) = rt.commit_step(&mut step) {
            break Halt::Stopped(StopReason::CommitError(e));
        }
        if let Err(e) = footprint.note_commit(rt, &step, &chosen_from) {
            break Halt::Stopped(StopReason::StaleObservations(e));
        }
        if let Some(stop) = post_commit_stop(rt, &step.result) {
            break Halt::Stopped(stop);
        }
        debug_assert_eq!(
            step.unit, chosen,
            "the chosen unit came from the runnable set, so the scheduler took it",
        );
        frames[depth]
            .footprints
            .insert(step.unit, footprint.clone());
        log.push(DecisionPoint {
            step: depth,
            runnable: chosen_from,
            chosen: step.unit,
            footprint,
        });
        depth += 1;
    };
    let alternate_choice = resume.and_then(|at| frames.get(at).map(|frame| frame.chosen));
    frames.truncate(depth);
    let run = Run {
        hash: rt.observable_hash(),
        invariant_break: rt.lv2_host().observability().first_invariant_break(),
        mfc_exception: rt.mfc_exception_at_drain().map(|e| e.to_string()),
        log,
        alternate_choice,
        dropped,
    };
    (run, halt)
}

/// Return the runnable set at this depth, using the recorded warp set when a warp
/// precedes selection.
fn deciding_set<'r>(frames: &[Frame], depth: usize, runnable: &'r [UnitId]) -> Cow<'r, [UnitId]> {
    if !runnable.is_empty() {
        return Cow::Borrowed(runnable);
    }
    Cow::Owned(
        frames
            .get(depth)
            .map(|frame| frame.warp_woke.clone())
            .unwrap_or_default(),
    )
}

/// Record at a warp depth the set the warp `woke` and the unit it
/// `delivered`, and drop the branches the warp cannot deliver.
fn reconcile_warp_frame(
    frame: &mut Frame,
    delivered: UnitId,
    woke: Vec<UnitId>,
    dropped: &mut Drops,
) {
    let before = std::mem::replace(&mut frame.warp_woke, woke);
    let decided = !before.is_empty();
    debug_assert!(
        !decided || before == frame.warp_woke,
        "a replayed prefix reached the same warp and it woke {:?}, not {before:?}",
        frame.warp_woke,
    );
    // A different unit would retire a branch the frame still owes.
    debug_assert!(
        !decided || frame.chosen == delivered,
        "the depth prescribed {:?} and the warp delivered {:?}",
        frame.chosen,
        delivered,
    );
    // A process exit can finish several units and leave
    // undeliverable branches at a warp.
    if !decided || frame.chosen != delivered {
        dropped.at_warp_visits += 1;
        for (head, below) in frame.wut.retain_branch(delivered) {
            dropped.at_warp += frame.drop_cost(head, &below);
        }
    }
    frame.chosen = delivered;
}

/// The sleep set and wakeup tree one depth inherits from the one above
/// [Abdulla2017 p:42:24 s:Algorithm 2 lines 17-18]. The sleep half is
/// the rule that keeps the sleepers independent of the step taken
/// [Godefroid1996 p:73 s:5.1].
///
/// A parent with no footprint for its chosen unit wakes every sleeper,
/// which costs exploration and no soundness.
fn inherit(frames: &[Frame]) -> (BTreeMap<UnitId, StepFootprint>, WakeupTree) {
    let Some(parent) = frames.last() else {
        return (BTreeMap::new(), WakeupTree::new());
    };
    let wut = parent.wut.subtree(parent.chosen);
    let Some(taken) = parent.footprints.get(&parent.chosen) else {
        return (BTreeMap::new(), wut);
    };
    let sleep = parent
        .sleep
        .iter()
        .filter(|(_, asleep)| !asleep.conflicts(taken))
        .map(|(unit, asleep)| (*unit, asleep.clone()))
        .collect();
    (sleep, wut)
}

/// Read the races of a maximal execution and record what each one owes
/// [Abdulla2017 p:42:24 s:Algorithm 2 lines 2-7].
///
/// A depth a warp resolved takes a branch like any other; [`choose`]
/// drops what the warp cannot deliver.
fn detect_races(log: &DecisionLog, frames: &mut [Frame]) {
    let execution = Execution::from_log(log);
    let relation = execution.happens_before();
    let events = execution.events();
    let precedes = |first: usize, second: usize| {
        first < second && relation.precedes(events[first].id, events[second].id)
    };
    for race in execution.races(&relation) {
        let (at, second) = (race.first.index, race.second.index);
        // Keep the intervening events that do not depend on the earlier
        // event. Append the later event.
        let mut sequence: Vec<SeqEvent> = (at + 1..second)
            .filter(|index| !precedes(at, *index))
            .map(|index| SeqEvent {
                unit: events[index].id.unit,
                index,
            })
            .collect();
        sequence.push(SeqEvent {
            unit: race.second.unit,
            index: second,
        });
        let Some(frame) = frames.get_mut(at) else {
            continue;
        };
        if already_explored(&frame.sleep, &sequence, &precedes) {
            continue;
        }
        frame.wut.insert(&sequence, &precedes);
    }
}

/// True when the search already ran an execution equivalent to
/// `sequence` from this prefix, so the race that asked for it owes
/// nothing [Abdulla2017 p:42:24 s:Algorithm 2 line 6].
///
/// This reads one half of the weak-initials set
/// [Abdulla2017 p:42:12 s:Lemma 4.2]: a sleeping unit that can lead the
/// sequence. This test must preserve unexplored branches below the sequence.
///
/// Facts: `explore.dpor.weak_initial`.
fn already_explored<F>(
    sleep: &BTreeMap<UnitId, StepFootprint>,
    sequence: &[SeqEvent],
    precedes: &F,
) -> bool
where
    F: Fn(usize, usize) -> bool,
{
    if sleep.is_empty() {
        return false;
    }
    let leaders = initials(sequence, precedes);
    sleep.keys().any(|unit| leaders.contains(unit))
}

/// Drop the branch each frame just explored, deepest first, and name
/// the depth the next execution re-decides at
/// [Abdulla2017 p:42:24 s:Algorithm 2 lines 20-21].
fn backtrack(frames: &mut Vec<Frame>) -> Option<usize> {
    while let Some(frame) = frames.last_mut() {
        let chosen = frame.chosen;
        frame.wut.remove_branch(chosen);
        if let Some(footprint) = frame.footprints.get(&chosen).cloned() {
            frame.sleep.insert(chosen, footprint);
        }
        if !frame.wut.is_empty() {
            return Some(frames.len() - 1);
        }
        frames.pop();
    }
    None
}

/// The unit one depth runs next [Abdulla2017 p:42:24 s:Algorithm 2
/// lines 11-16].
///
/// Drop branches whose heads cannot run at this depth. [`Frame::drop_cost`] accounts
/// for their sequences.
fn choose(frame: &mut Frame, runnable: &[UnitId], dropped: &mut usize) -> Option<UnitId> {
    while let Some(unit) = frame.wut.min_branch() {
        if runnable.contains(&unit) {
            return Some(unit);
        }
        let below = frame
            .wut
            .remove_branch(unit)
            .expect("min_branch named this branch, so the tree holds it");
        *dropped += frame.drop_cost(unit, &below);
    }
    let unit = runnable
        .iter()
        .find(|unit| !frame.sleep.contains_key(unit))
        .copied()?;
    frame.wut = WakeupTree::single(unit);
    Some(unit)
}

#[cfg(test)]
#[path = "tests/optimal_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/already_explored_tests.rs"]
mod already_explored_tests;

#[cfg(test)]
#[path = "tests/dropped_once_tests.rs"]
mod dropped_once_tests;

#[cfg(test)]
#[path = "tests/warp_retire_tests.rs"]
mod warp_retire_tests;
