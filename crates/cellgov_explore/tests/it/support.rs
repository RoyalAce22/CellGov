//! Builders and checks that several integration test modules share.

#[path = "../../src/tests/fake_isa_support.rs"]
#[expect(
    dead_code,
    reason = "the unit tests build writers_runtime workloads; no integration test does"
)]
mod fake_isa;

pub(crate) use fake_isa::{fake_isa_runtime, store_then_end};
