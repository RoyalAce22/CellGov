//! What CellGov did with a call of the guest.

use crate::Gap;

/// The number of a call, with the kind of the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CallNumber {
    /// A system call of LV2, from r11.
    System(u64),
    /// A hypercall of LV1, from r11.
    Hypercall(u64),
}

/// What CellGov did with one call, as the site that answers it states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use]
pub enum Outcome {
    /// CellGov models the call.
    Handled,
    /// CellGov gave a stubbed or assumed result, because it lacks this part.
    Stubbed(Gap),
    /// CellGov has no answer, because it lacks this part.
    Missing(Gap),
}

impl Outcome {
    /// The part that CellGov lacks, or `None` for a handled call.
    pub const fn gap(self) -> Option<Gap> {
        match self {
            Self::Handled => None,
            Self::Stubbed(gap) | Self::Missing(gap) => Some(gap),
        }
    }
}
