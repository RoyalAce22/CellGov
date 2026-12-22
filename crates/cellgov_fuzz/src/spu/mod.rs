//! This module runs SPU instruction and sequence campaigns from interpreter descriptors.
//! If a run includes case zero and uses generated words, the sequence engine first replays committed relation counterexamples.

mod assess;
mod catalog;
mod counterexample;
mod execute;
mod fused_results;
mod generate;
mod instructions;
mod local_stores;
mod record;
mod sequence_relations;
mod sequences;

pub use catalog::{relation_catalog, RelationCatalog, CATALOG_JSON, CATALOG_MARKDOWN};
pub use counterexample::{CounterexampleError, CounterexampleStoreError, RelationCounterexample};
pub use fused_results::{check_fused_results, FusedResult, FusedResultVerdict, FusedResultsError};

pub(crate) use counterexample::counterexample_path;
pub use instructions::run_instructions;
pub use sequence_relations::{
    check_dead_sets, check_preconditions, measured_ulp, DeadSetFinding, PreconditionFinding,
};
pub use sequences::run_sequences;

pub(crate) use instructions::{
    declared_relation_checks, instruction_case_words, run_instructions_with,
};
pub(crate) use sequences::{run_sequences_with, sequence_case_words};
