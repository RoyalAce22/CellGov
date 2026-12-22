//! Byte masking for volatile and identity ranges in observations.

use crate::manifest::RegionRange;

use super::Observation;

/// Zero every byte `ranges` declare in `observation`'s regions.
///
/// The mask skips missing regions and clips ranges to the bytes present.
/// Comparison still reports missing regions and lengths.
pub fn blank_volatile(observation: &mut Observation, ranges: &[RegionRange]) {
    for range in ranges {
        for region in observation
            .memory_regions
            .iter_mut()
            .filter(|r| r.name == range.region)
        {
            let len = region.data.len() as u64;
            let start = range.offset.min(len);
            let end = range.offset.saturating_add(range.size).min(len);
            // start <= end <= len, and len came from a usize.
            region.data[start as usize..end as usize].fill(0);
        }
    }
}

/// Find the first nonzero byte in the declared ranges by region name and byte offset.
/// Only bytes present in the observation can match.
pub fn first_unblanked(observation: &Observation, ranges: &[RegionRange]) -> Option<(String, u64)> {
    for range in ranges {
        for region in observation
            .memory_regions
            .iter()
            .filter(|r| r.name == range.region)
        {
            let len = region.data.len() as u64;
            let start = range.offset.min(len);
            let end = range.offset.saturating_add(range.size).min(len);
            // start <= end <= len, and len came from a usize.
            let span = &region.data[start as usize..end as usize];
            if let Some(at) = span.iter().position(|&b| b != 0) {
                return Some((region.name.clone(), start + at as u64));
            }
        }
    }
    None
}

#[cfg(test)]
#[path = "tests/mask_tests.rs"]
mod tests;
