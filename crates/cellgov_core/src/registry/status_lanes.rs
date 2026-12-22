//! Incremental hashes of unit statuses and runnable membership.
//!
//! A status lane holds the effective status code plus one. An unregistered
//! ID contributes zero. The runnable lane holds one for Runnable and zero
//! otherwise, independent of queue order.
//!
//! Each hash uses its own seed and sums keyed lane values modulo `2^128`
//! [Black1999 p:13 s:4.3]. Refresh replaces the contribution of each stale
//! lane [WegmanCarter1981 p:277 s:5] and adds or subtracts changed runnable
//! membership [WegmanCarter1981 p:276 s:5].
//!
//! Over sampled keys, two distinct fixed inputs collide in the upper 64
//! bits with probability at most 2^-64 [LemireKaser2014 p:4 s:3]
//! [LemireKaser2014 p:2 s:1]. The runtime must keep hash values out of state
//! selection
//! [CarterWegman1979 p:147 s:Properties of Universal Classes].

use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;

/// The SplitMix64 seed of the unit-status keys, distinct from the seeds
/// of the other state hashes.
pub(super) const STATUS_KEY_SEED: u64 = 0x756e_6974_7374_6174;

/// The SplitMix64 seed of the runnable-set keys.
pub(super) const RUNNABLE_KEY_SEED: u64 = 0x7275_6e6e_6162_6c65;

/// The status lane of a registered Runnable unit.
pub(super) const RUNNABLE_LANE: u64 = 1;

/// Key `k` of the unit-status key stream.
#[inline]
pub(super) fn status_key(k: u64) -> u128 {
    cellgov_mem::indexed_key(STATUS_KEY_SEED, k)
}

/// Key `k` of the runnable-set key stream.
#[inline]
pub(super) fn runnable_key(k: u64) -> u128 {
    cellgov_mem::indexed_key(RUNNABLE_KEY_SEED, k)
}

/// The lane of a unit whose effective status is `status`, or of an
/// unregistered id for `None`.
#[inline]
pub(super) fn status_lane(status: Option<UnitStatus>) -> u64 {
    status.map_or(0, |s| u64::from(status_byte(s)) + 1)
}

/// Explicit `UnitStatus -> u8` mapping for the status lanes.
///
/// Exhaustive (no `_ =>`): adding a `UnitStatus` variant without updating
/// this is a compile error, not a silent hash drift.
fn status_byte(status: UnitStatus) -> u8 {
    match status {
        UnitStatus::Runnable => 0,
        UnitStatus::Blocked => 1,
        UnitStatus::Faulted => 2,
        UnitStatus::Finished => 3,
        UnitStatus::Suspended => 4,
    }
}

/// The two sums a refresh brings up to date.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct LaneSums {
    /// The unit-status accumulator.
    pub(super) status: u128,
    /// The runnable-set accumulator.
    pub(super) runnable: u128,
}

/// The accumulators, the lane each unit last contributed, and the ids
/// whose lane can differ from its value at the previous read.
#[derive(Clone, Debug)]
pub(super) struct StatusLanes {
    sums: LaneSums,
    /// Lane value in `sums` per unit id; an id past the end holds 0.
    lanes: Vec<u64>,
    /// Whether an id is in `stale_ids`.
    stale: Vec<bool>,
    stale_ids: Vec<UnitId>,
}

impl Default for StatusLanes {
    fn default() -> Self {
        Self {
            sums: LaneSums {
                status: status_key(0),
                runnable: runnable_key(0),
            },
            lanes: Vec::new(),
            stale: Vec::new(),
            stale_ids: Vec::new(),
        }
    }
}

impl StatusLanes {
    /// Record that the effective status of `id` can differ from its lane.
    #[inline]
    pub(super) fn mark(&mut self, id: UnitId) {
        let i = id.raw() as usize;
        if i >= self.stale.len() {
            self.stale.resize(i + 1, false);
            self.lanes.resize(i + 1, 0);
        }
        if !self.stale[i] {
            self.stale[i] = true;
            self.stale_ids.push(id);
        }
    }

    /// Bring every stale lane up to date from `lane_of` and return both
    /// sums. O(stale ids).
    pub(super) fn refresh(&mut self, lane_of: impl Fn(UnitId) -> u64) -> LaneSums {
        for id in self.stale_ids.drain(..) {
            let i = id.raw() as usize;
            let new = lane_of(id);
            let old = self.lanes[i];
            if new != old {
                let k = id.raw() + 1;
                let delta = u128::from(new).wrapping_sub(u128::from(old));
                self.sums.status = self
                    .sums
                    .status
                    .wrapping_add(status_key(k).wrapping_mul(delta));
                if old == RUNNABLE_LANE {
                    self.sums.runnable = self.sums.runnable.wrapping_sub(runnable_key(k));
                } else if new == RUNNABLE_LANE {
                    self.sums.runnable = self.sums.runnable.wrapping_add(runnable_key(k));
                }
                self.lanes[i] = new;
            }
            self.stale[i] = false;
        }
        self.sums
    }
}

#[cfg(test)]
#[path = "tests/status_lanes_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/runnable_set_tests.rs"]
mod runnable_set_tests;
