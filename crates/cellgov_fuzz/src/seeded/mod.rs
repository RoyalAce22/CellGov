//! Hooks that inject defects to exercise the fuzz checks. Outside tests,
//! the hooks leave normal execution unchanged.
//!
//! Facts: `testing.seeded.ground_truth`, `testing.seeded.common_result`, `testing.seeded.reference`, `testing.seeded.relation_faults`, `testing.seeded.mutation_score`.

#[cfg(test)]
mod defect;
#[cfg(not(test))]
mod disabled;
#[cfg(test)]
mod enabled;

#[cfg(test)]
pub(crate) use defect::SeededDefect;
#[cfg(not(test))]
pub(crate) use disabled::*;
#[cfg(test)]
pub(crate) use enabled::*;

#[cfg(test)]
#[path = "../tests/seeded_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/seeded_relation_tests.rs"]
mod relation_tests;

#[cfg(test)]
#[path = "../tests/seeded_sequence_tests.rs"]
mod sequence_tests;
