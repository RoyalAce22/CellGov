//! The PPE's issue timing: the measured terms and the documented ones.
//!
//! The measured values come from the `ppu_issue_timing` and
//! `ppu_issue_table` captures (CECH-2001A, 4.93 CEX,
//! `tests/micro/<subsystem>/<probe>/ps3/cech20-cex-493/`). Each probe times each loop
//! with `mftb` five times. A measured value is one of:
//!
//! - the fastest of the five at [`PPU_CYCLES_PER_TB_TICK`], rounded to the
//!   nearest cycle;
//! - a term of the PPU's issue model that the item's doc ties to a loop's
//!   fastest run.
//!
//! The test `crates/cellgov_ppu/tests/it/console_ppu_issue_timing.rs`
//! derives the `ppu_issue_timing` values of the first kind again. It also
//! replays the loops of both probes through the issue model. The
//! documented values carry the page that states them.

mod geometry;
mod latency;
mod pipeline;
mod sector_cross;
mod smt;
mod storage;
mod syscall;
mod vector;

pub use self::{
    geometry::*, latency::*, pipeline::*, sector_cross::*, smt::*, storage::*, syscall::*,
    vector::*,
};

#[cfg(test)]
#[path = "tests/ppu_issue_tests.rs"]
mod tests;
