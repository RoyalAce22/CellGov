//! Partial-order-reduction workloads with externally published counts.
//!
//! Facts: `dpor.observers.two_unread_writes`.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use crate::support::fake_isa_runtime;
use cellgov_core::Runtime;
use cellgov_exec::fake_isa::FakeOp;
use cellgov_explore::{explore_optimal, ExplorationConfig};

/// Space variables more than four bytes apart to prevent overlap between accesses.
const X: u64 = 0;
const Y: u64 = 8;
const Z: u64 = 16;
const G: u64 = 24;

fn store(addr: u64, value: u32) -> Vec<FakeOp> {
    vec![FakeOp::LoadImm(value), FakeOp::SharedStore { addr, len: 4 }]
}

fn load(addr: u64) -> Vec<FakeOp> {
    vec![FakeOp::SharedLoad { addr, len: 4 }]
}

fn program(mut programs: Vec<Vec<FakeOp>>) -> Runtime {
    for ops in &mut programs {
        ops.push(FakeOp::End);
    }
    fake_isa_runtime(256, 1, 400, &programs)
}

fn classes(make: fn() -> Runtime) -> usize {
    let result = explore_optimal(
        make,
        &ExplorationConfig {
            max_schedules: 100_000,
            max_steps_per_run: 10_000,
        },
    );
    result
        .classes_explored
        .expect("the search covered every class")
}

/// `Abdulla2017`'s writer-readers program.
fn writer_readers() -> Runtime {
    program(vec![
        store(X, 1),
        [load(Y), load(X)].concat(),
        [load(Z), load(X)].concat(),
    ])
}

/// [Abdulla2017 p:42:5 s:2].
#[test]
fn the_writer_readers_program_has_the_published_four_classes() {
    // Three accesses to `x` order six ways. Two orders that differ only in the order of
    // adjacent reads are the same trace. That merges two pairs, so four remain.
    assert_eq!(classes(writer_readers), 4);
}

/// `Aronis2018`'s writers program.
fn writers() -> Runtime {
    program(vec![
        [store(X, 1), store(Y, 1)].concat(),
        [store(X, 2), store(Y, 2)].concat(),
    ])
}

/// [Aronis2018 p:231 s:2] Independent write orders for the two variables give four traces.
#[test]
fn the_writers_program_has_the_published_four_classes() {
    assert_eq!(classes(writers), 4);
}

/// `Aronis2018`'s second program.
fn two_writers_and_a_reader() -> Runtime {
    program(vec![store(X, 1), store(X, 2), load(X)])
}

/// [Aronis2018 p:231 s:2] Each pair of accesses interferes, giving six traces.
#[test]
fn the_two_writers_and_a_reader_program_has_the_published_six_classes() {
    assert_eq!(classes(two_writers_and_a_reader), 6);
}

/// `Abdulla2024`'s example program.
fn four_units_over_four_variables() -> Runtime {
    program(vec![
        store(X, 1),
        [store(Y, 1), store(Z, 1)].concat(),
        [store(G, 1), load(Y), load(X)].concat(),
        [load(Y), load(Z), load(X)].concat(),
    ])
}

#[test]
fn the_four_unit_program_is_ported_without_a_published_count() {
    // The paper states no class count for this program. The count here is a regression pin
    // that this search produced.
    assert_eq!(classes(four_units_over_four_variables), 32);
}
