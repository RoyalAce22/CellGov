//! Defines which observed results an SPU instruction sequence shares with a partner.
//! A partner can be a guest sequence or a fused reference.
//! Rows number symbolic registers in order of first use so one row can
//! describe multiple register assignments.

mod catalog;
mod describe;
mod lanes;
mod rows_branch;
mod rows_compare;
mod rows_float;
mod rows_integer;
mod rows_memory;
mod rows_shuffle;
mod types;

pub use catalog::sequence_relations;
pub use describe::{isa_citation, SpuSequenceRelationText};
pub use lanes::ulp_distance;
pub use types::*;

#[cfg(test)]
#[path = "tests/sequence_relations_tests.rs"]
mod tests;
