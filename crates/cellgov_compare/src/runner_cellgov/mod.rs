//! Convert scenario results ([`observe`]) and completed boots ([`observe_from_boot`]) into observations.

mod boot;
mod region;
mod scenario;

pub use boot::{observe_from_boot, BootOutcome, BootOutcomeParseError};
pub use region::{region_descriptors, RegionDescriptor, RegionExtractError, SpaceSnapshots};
pub use scenario::{
    observe, observe_checked, observe_with_determinism_check, CheckedRun, DeterminismError,
    ObserveDisagreement, ObserveError,
};

#[cfg(test)]
#[path = "tests/refusal_tests.rs"]
mod refusal_tests;
