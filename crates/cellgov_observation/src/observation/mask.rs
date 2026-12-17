//! Byte masking over declared ranges: the volatile bytes a hardware run
//! legitimately varies, zeroed on each side before two observations are
//! compared, and the identity bytes a committed capture must hold as
//! zeros.

use crate::manifest::RegionRange;

use super::Observation;

/// Zero every byte `ranges` declare in `observation`'s regions.
///
/// Each range names a region and a byte span from the region start. A
/// range whose region the observation lacks, or the part of a range
/// past the end of a region's data, blanks nothing: the comparison that
/// follows already reports a missing region or a length difference,
/// and blanking never hides one.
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

/// The first nonzero byte that `ranges` declare in `observation`'s
/// regions, as the region name and the byte's offset from the region
/// start. `None` when each such byte is zero.
///
/// The part of a range past the end of a region's data holds no byte,
/// so it holds no nonzero byte.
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
