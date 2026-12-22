//! Builds PPU vectors from the architecture documents. Checks console results against documented values.
//! For results that the documents leave open, compares interpreter replay with console results that agree across both runs.
//! No documented value comes from a console, an emulator or a host floating-point unit.

mod capture;
mod encode;
mod generate;
mod open;
mod replay;
mod set;
mod vector;

pub use crate::spu_documented::digest;
pub use capture::{
    compare_capture, read_frame, slots, CaptureReport, ConsoleCapture, ConsoleRun, Disagreement,
    FrameError,
};
pub use generate::documented_vectors;
pub use open::{open_places, OpenAt, OpenPlace};
pub use replay::{
    replay_documented, run_vector, DocumentedDifference, DocumentedReplay, StoppedVector,
    MEM_BASE_GPR, MEM_BYTES, REPLAY_MEM_BASE,
};
pub use set::Set;
pub use vector::{
    case_table, render, to_json_line, Component, DocumentedVector, Location, Verdict,
};

#[cfg(test)]
#[path = "../tests/ppu_documented_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/ppu_documented_open_tests.rs"]
mod open_tests;

#[cfg(test)]
#[path = "../tests/ppu_documented_clean_tests.rs"]
mod clean_tests;

#[cfg(test)]
#[path = "../tests/ppu_documented_citation_tests.rs"]
mod citation_tests;
