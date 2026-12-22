//! Builds SPU floating-point vectors from the architecture documents and
//! replays them through the interpreter. Each vector component names the
//! source page for its expected bits or the question that the documents leave open.
//! No expected value comes from a console, an emulator or a host floating-point unit.

mod dyadic;
mod generate;
mod model;
mod question;
mod replay;
mod vector;

pub use generate::documented_vectors;
pub use question::{Question, VectorClass};
pub use replay::{
    replay_documented, run_vector, DocumentedDifference, DocumentedReplay, StoppedVector,
};
pub use vector::{digest, render, to_json_line, Component, DocumentedVector, Location, Verdict};

#[cfg(test)]
#[path = "../tests/spu_documented_tests.rs"]
mod tests;
