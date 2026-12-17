//! Waives the identity ranges of a console capture before the compare.
//! The console runner zeroes those bytes before it commits the capture,
//! so the other side differs there by construction. A differing run that
//! one identity range, or one span of touching ranges, holds whole
//! classifies as [`DivergenceClass::Identity`]. The waiver zeroes that
//! run on both sides.

use std::ops::Range;

use crate::classify::{classify, ClassifierContext, DivergenceClass};
use crate::manifest::ConsoleManifest;
use crate::observation::Observation;
use crate::observation_compare::{compare_observations, RegionPairOutcome};

/// The classifier context of `manifest`: its `[ps3] identity` ranges at
/// their guest addresses, in address order, and no other range. Ranges
/// that touch merge into one, so a run that crosses from one into the
/// next is held whole.
pub fn identity_context(manifest: &ConsoleManifest) -> ClassifierContext {
    let mut declared = manifest.identity_guest_ranges();
    declared.sort_by_key(|range| range.start);
    let mut identity_ranges: Vec<Range<u64>> = Vec::with_capacity(declared.len());
    for range in declared {
        match identity_ranges.last_mut() {
            Some(last) if last.end == range.start => last.end = range.end,
            _ => identity_ranges.push(range),
        }
    }
    let ctx = ClassifierContext {
        identity_ranges,
        ..ClassifierContext::default()
    };
    ctx.debug_assert_disjoint();
    ctx
}

/// Zero, on both sides, each differing run of `a` and `b` that
/// [`classify`] under `ctx` calls [`DivergenceClass::Identity`].
/// Returns the number of bytes zeroed on each side.
///
/// A run that an identity range holds only in part stays, so the
/// comparison that follows still reports it.
pub fn waive_identity(a: &mut Observation, b: &mut Observation, ctx: &ClassifierContext) -> u64 {
    let result = compare_observations(a, b);
    // One pair per region, in region order, whenever the counts agree.
    let mut waived = Vec::new();
    for (index, pair) in result.region_compare.pairs.iter().enumerate() {
        let RegionPairOutcome::ByteDivergence { addr, bytes, .. } = pair else {
            continue;
        };
        let (a_data, b_data) = (&a.memory_regions[index].data, &b.memory_regions[index].data);
        for run in bytes {
            // classify panics on a run whose guest end does not fit in
            // u64; no identity range can hold such a run, so it stays.
            let fits = addr
                .checked_add(run.offset)
                .and_then(|start| start.checked_add(run.length))
                .is_some();
            if fits && classify(run, *addr, ctx, a_data, b_data) == DivergenceClass::Identity {
                waived.push((index, run.offset as usize, run.length as usize));
            }
        }
    }
    let mut total = 0u64;
    for (index, offset, length) in waived {
        // compare_observations walked only regions of equal length on
        // both sides, so the run lies inside both.
        a.memory_regions[index].data[offset..offset + length].fill(0);
        b.memory_regions[index].data[offset..offset + length].fill(0);
        total += length as u64;
    }
    total
}

/// [`waive_identity`] under the [`identity_context`] of `manifest`.
pub fn waive_declared_identity(
    a: &mut Observation,
    b: &mut Observation,
    manifest: &ConsoleManifest,
) -> u64 {
    waive_identity(a, b, &identity_context(manifest))
}

#[cfg(test)]
#[path = "tests/identity_waiver_tests.rs"]
mod tests;
