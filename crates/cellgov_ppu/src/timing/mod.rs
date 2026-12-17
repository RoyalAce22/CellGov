//! The PPE's in-order issue model: the core cycles a PPU thread's
//! instructions take.
//!
//! [`op`] classifies each retired instruction: the units it occupies, the
//! registers it reads and writes, and the latency of each write.
//! [`pipeline`] then issues it against the fetch, dispatch and issue
//! rules. Loads look up the tag-only caches of [`cache`]. Branches use
//! the branch history table and the link stack of [`predictor`]. A
//! thread's cycle is the earliest cycle its next instruction can issue
//! at. A batch charges the cycles its instructions advance that cycle.

mod cache;
mod erat;
mod ncu;
mod op;
mod pipeline;
mod predictor;

pub(crate) use op::{classify, Op, Tail};

#[cfg(test)]
pub(crate) use op::Kind;
pub(crate) use pipeline::{Core, PpeTiming};

#[cfg(test)]
#[path = "tests/timing_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/pressure_tests.rs"]
mod pressure_tests;

#[cfg(test)]
#[path = "tests/divide_queue_tests.rs"]
mod divide_queue_tests;

#[cfg(test)]
#[path = "tests/viq_stage_tests.rs"]
mod viq_stage_tests;

#[cfg(test)]
#[path = "tests/priority_tests.rs"]
mod priority_tests;

#[cfg(test)]
#[path = "tests/branch_prediction_tests.rs"]
mod branch_prediction_tests;

#[cfg(test)]
#[path = "tests/fused_retire_tests.rs"]
mod fused_retire_tests;

#[cfg(test)]
#[path = "tests/fused_or_add_tests.rs"]
mod fused_or_add_tests;

#[cfg(test)]
#[path = "tests/touch_flush_tests.rs"]
mod touch_flush_tests;

#[cfg(test)]
#[path = "tests/cache_tag_tests.rs"]
mod cache_tag_tests;

#[cfg(test)]
#[path = "tests/line_cross_tests.rs"]
mod line_cross_tests;

#[cfg(test)]
#[path = "tests/range_registers_tests.rs"]
mod range_registers_tests;

#[cfg(test)]
#[path = "tests/vsu_queue_pressure_tests.rs"]
mod vsu_queue_pressure_tests;

#[cfg(test)]
#[path = "tests/mfvscr_younger_tests.rs"]
mod mfvscr_younger_tests;

#[cfg(test)]
#[path = "tests/sector_cross_tests.rs"]
mod sector_cross_tests;
