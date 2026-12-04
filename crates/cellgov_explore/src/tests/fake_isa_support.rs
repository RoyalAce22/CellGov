//! Fake-ISA runtime builders that the explore tests share.
//!
//! The unit tests mount this file as `crate::fake_isa_support`. The
//! integration tests mount the same file through their `support`
//! module. Each item therefore names other crates by their external
//! paths and never through `crate::`.

use cellgov_core::Runtime;
use cellgov_exec::fake_isa::{FakeIsaUnit, FakeOp};
use cellgov_testkit::fixtures::ScenarioFixture;
use cellgov_time::Budget;

/// Committed-memory size, in bytes, of a [`writers_runtime`].
const WRITERS_MEMORY: usize = 64;
/// Per-step budget of a [`writers_runtime`].
const WRITERS_BUDGET: u64 = 100;
/// Step cap of a [`writers_runtime`].
const WRITERS_MAX_STEPS: usize = 100;

/// A program that loads `imm`, stores it over the four bytes at `addr`,
/// and then ends.
pub(crate) fn store_then_end(imm: u32, addr: u64) -> Vec<FakeOp> {
    vec![
        FakeOp::LoadImm(imm),
        FakeOp::SharedStore { addr, len: 4 },
        FakeOp::End,
    ]
}

/// A runtime that registers one fake-ISA unit for each program, in
/// slice order.
///
/// The runtime has `memory` bytes of committed memory, a per-step
/// `budget` and a cap of `max_steps` steps.
pub(crate) fn fake_isa_runtime(
    memory: usize,
    budget: u64,
    max_steps: usize,
    programs: &[Vec<FakeOp>],
) -> Runtime {
    let programs = programs.to_vec();
    ScenarioFixture::builder()
        .memory_size(memory)
        .budget(Budget::new(budget))
        .max_steps(max_steps)
        .register(move |rt: &mut Runtime| {
            for program in programs {
                rt.register_unit_with(|id| FakeIsaUnit::new(id, program));
            }
        })
        .build()
        .build_runtime()
}

/// A runtime with one [`store_then_end`] unit for each `(imm, addr)`
/// writer, in slice order.
///
/// The runtime has 64 bytes of memory, a per-step budget of 100 and a
/// cap of 100 steps. Use [`fake_isa_runtime`] for other settings.
pub(crate) fn writers_runtime(writers: &[(u32, u64)]) -> Runtime {
    let programs: Vec<Vec<FakeOp>> = writers
        .iter()
        .map(|&(imm, addr)| store_then_end(imm, addr))
        .collect();
    fake_isa_runtime(WRITERS_MEMORY, WRITERS_BUDGET, WRITERS_MAX_STEPS, &programs)
}
