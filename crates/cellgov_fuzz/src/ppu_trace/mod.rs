//! Compares single-instruction PPU trace records with CellGov replay.
//! Reports disagreements by decoded kind and explains when the console
//! or architecture documents can settle them.
//!
//! Facts: `testing.differential.known_answer`.

mod console;
mod replay;

pub use console::{console_vectors, ConsoleSide, ConsoleVector, PpuTraceReferenceError};
pub use replay::{
    differing_fields, kind_name, replay_trace, PpuTraceClass, PpuTraceFailure, PpuTraceKindRow,
    PpuTraceOptions, PpuTraceReport,
};

#[cfg(test)]
#[path = "../tests/ppu_trace_tests.rs"]
mod tests;
