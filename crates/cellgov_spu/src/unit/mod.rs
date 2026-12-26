//! The SPU execution unit:
//!
//! - its state
//! - the transfer path into local store
//! - the pipeline-free parts of a step ([`step`])
//! - the `ExecutionUnit` impl

mod exec_unit;
mod spu_unit;
pub mod step;
mod transfer;

pub use spu_unit::{SpuExecutionUnit, SpuSnapshot};

#[cfg(test)]
#[path = "tests/mfc_issue_support.rs"]
pub(crate) mod mfc_issue_support;

#[cfg(test)]
#[path = "tests/inhibited_refusal_step_tests.rs"]
mod inhibited_refusal_step_tests;

#[cfg(test)]
#[path = "tests/read_intent_tests.rs"]
mod read_intent_tests;

#[cfg(test)]
#[path = "tests/fall_through_wrap_tests.rs"]
mod fall_through_wrap_tests;

#[cfg(test)]
#[path = "tests/tag_id_tests.rs"]
mod tag_id_tests;

#[cfg(test)]
#[path = "tests/getllar_tests.rs"]
mod getllar_tests;

#[cfg(test)]
#[path = "tests/atomic_line_tests.rs"]
mod atomic_line_tests;

#[cfg(test)]
#[path = "tests/atomic_segment_tests.rs"]
mod atomic_segment_tests;

#[cfg(test)]
#[path = "tests/fault_diag_tests.rs"]
mod fault_diag_tests;

#[cfg(test)]
#[path = "tests/local_memory_hash_tests.rs"]
mod local_memory_hash_tests;

#[cfg(test)]
#[path = "tests/stop_restart_tests.rs"]
mod stop_restart_tests;

#[cfg(test)]
#[path = "tests/invalid_instruction_tests.rs"]
mod invalid_instruction_tests;

#[cfg(test)]
#[path = "tests/problem_state_tests.rs"]
mod problem_state_tests;

#[cfg(test)]
#[path = "tests/raise_channel_events_tests.rs"]
mod raise_channel_events_tests;

#[cfg(test)]
#[path = "tests/channel_read_slot_tests.rs"]
mod channel_read_slot_tests;

#[cfg(test)]
#[path = "tests/interrupt_tests.rs"]
mod interrupt_tests;

#[cfg(test)]
#[path = "tests/snapshot_tests.rs"]
mod snapshot_tests;

#[cfg(test)]
#[path = "tests/clock_read_tests.rs"]
mod clock_read_tests;

#[cfg(test)]
#[path = "tests/restored_unit_tests.rs"]
mod restored_unit_tests;

#[cfg(test)]
#[path = "tests/area_unit_tests.rs"]
mod area_unit_tests;

#[cfg(test)]
#[path = "tests/owned_line_tests.rs"]
mod owned_line_tests;
