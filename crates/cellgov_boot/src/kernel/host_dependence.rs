//! Whether a kernel run depends on the host that made it.

use cellgov_diag::Gap;
use cellgov_lv1::{HypercallRefusal, MissingSectors, RefusedSegment, SegmentRefusal};
use cellgov_ps3_abi::lv1::call::AUTHENTICATE_PROGRAM_SEGMENT;

use super::{KernelRun, KernelRunStop, SegmentServiceUnavailable};

/// What a kernel run took from its host, so another host can get other
/// results from the same kernel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostDependence {
    /// The segment service had no key for a program. The kernel takes
    /// another path after a failed authentication.
    SegmentKey(RefusedSegment),
    /// The host had no memory for a program segment.
    SegmentHostMemory(RefusedSegment),
    /// The run stopped at a program segment request, and it has no segment
    /// service.
    NoSegmentService {
        /// The gap of the refusal.
        what: Gap,
        /// Why the run has no service.
        unavailable: SegmentServiceUnavailable,
    },
    /// The run reached its step cap.
    StepCap,
    /// A sector source gave no bytes, so the run stopped where the host did
    /// not give a file.
    SectorSource(Box<MissingSectors>),
}

impl KernelRun {
    /// The first [`HostDependence`] of the run, or `None` when every host
    /// gives the same run from the same sector sources.
    ///
    /// The content of a source is an input of the run, which
    /// [`Self::sector_identities`] names. A host with another tree of files
    /// can get another run, and this function does not report that.
    ///
    /// `no_segments` says why the run has no program segment service.
    pub fn host_dependence(
        &self,
        no_segments: Option<&SegmentServiceUnavailable>,
    ) -> Option<HostDependence> {
        self.segment_dependence(no_segments).or_else(|| {
            if matches!(self.stop, KernelRunStop::StepCap) {
                return Some(HostDependence::StepCap);
            }
            match &self.missing_sectors {
                Some(missing @ MissingSectors::Source { .. }) => {
                    Some(HostDependence::SectorSource(Box::new(missing.clone())))
                }
                // Each other reason is the same on each host.
                Some(
                    MissingSectors::NoSource { .. }
                    | MissingSectors::FlagClear { .. }
                    | MissingSectors::FlagSet { .. },
                )
                | None => None,
            }
        })
    }

    fn segment_dependence(
        &self,
        no_segments: Option<&SegmentServiceUnavailable>,
    ) -> Option<HostDependence> {
        for &refused in &self.refused_segments {
            match refused.reason {
                SegmentRefusal::NoKey => return Some(HostDependence::SegmentKey(refused)),
                SegmentRefusal::NoHostMemory => {
                    return Some(HostDependence::SegmentHostMemory(refused))
                }
                // Each other reason is the same on each host.
                SegmentRefusal::Damaged { .. } | SegmentRefusal::Unsupported { .. } => {}
            }
        }
        let KernelRunStop::Refused(HypercallRefusal::UnmodelledInput {
            number: AUTHENTICATE_PROGRAM_SEGMENT,
            what,
            ..
        }) = &self.stop
        else {
            return None;
        };
        debug_assert!(
            self.segment_service.is_some() || no_segments.is_some(),
            "the caller of a run with no segment service gives the reason"
        );
        no_segments.map(|unavailable| HostDependence::NoSegmentService {
            what: *what,
            unavailable: unavailable.clone(),
        })
    }
}

#[cfg(test)]
#[path = "tests/host_dependence_tests.rs"]
mod tests;
