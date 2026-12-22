//! Byte-level memory-region diff.

use crate::observation::NamedMemoryRegion;

use super::types::MemoryDivergence;

/// Pair regions by name. A missing region diverges at offset zero.
/// Zero padding lets the scan find differing bytes in the surplus. A length mismatch always diverges.
pub(super) fn find_memory_divergence(
    expected: &[NamedMemoryRegion],
    actual: &[NamedMemoryRegion],
) -> Option<MemoryDivergence> {
    for exp in expected {
        let Some(act) = actual.iter().find(|r| r.name == exp.name) else {
            return Some(MemoryDivergence {
                region: exp.name.clone(),
                offset: 0,
                expected: exp.data.first().copied().unwrap_or(0),
                actual: 0,
                lengths: None,
            });
        };
        if let Some(divergence) = region_divergence(exp, act) {
            return Some(divergence);
        }
    }
    for act in actual {
        if !expected.iter().any(|r| r.name == act.name) {
            return Some(MemoryDivergence {
                region: act.name.clone(),
                offset: 0,
                expected: 0,
                actual: act.data.first().copied().unwrap_or(0),
                lengths: None,
            });
        }
    }
    None
}

/// The first divergence between two regions of one name: a differing
/// byte under zero padding, else the end of the shorter side.
fn region_divergence(exp: &NamedMemoryRegion, act: &NamedMemoryRegion) -> Option<MemoryDivergence> {
    let lengths = (exp.data.len() != act.data.len()).then_some((exp.data.len(), act.data.len()));
    let len = exp.data.len().max(act.data.len());
    for i in 0..len {
        let e = exp.data.get(i).copied().unwrap_or(0);
        let a = act.data.get(i).copied().unwrap_or(0);
        if e != a {
            return Some(MemoryDivergence {
                region: exp.name.clone(),
                offset: i,
                expected: e,
                actual: a,
                lengths,
            });
        }
    }
    let (exp_len, act_len) = lengths?;
    let offset = exp_len.min(act_len);
    Some(MemoryDivergence {
        region: exp.name.clone(),
        offset,
        expected: exp.data.get(offset).copied().unwrap_or(0),
        actual: act.data.get(offset).copied().unwrap_or(0),
        lengths,
    })
}

#[cfg(test)]
#[path = "tests/memory_tests.rs"]
mod tests;
