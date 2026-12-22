//! The PPE's issue timing: the terms that console captures measure and
//! the terms that the hardware documents give.
//!
//! A measured value is one of:
//!
//! - the fastest of a loop's five runs at [`PPU_CYCLES_PER_TB_TICK`],
//!   rounded to the nearest cycle;
//! - a term of the PPU's issue model that the item's doc ties to a
//!   capture.
//!
//! A documented value carries its citation. The test
//! `crates/cellgov_ppu/tests/it/console_ppu_issue_timing.rs` derives the
//! `ppu_issue_timing` values again and replays the loops through the
//! issue model.
//!
//! Facts: `docs/reference/facts/hw/ppu_timing.md` and
//! `docs/reference/facts/hw/ppu_storage.md`.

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
