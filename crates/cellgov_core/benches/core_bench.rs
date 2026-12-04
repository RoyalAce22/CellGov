//! Core runtime microbenchmarks.

#![allow(missing_docs)]
#![allow(
    clippy::unwrap_used,
    reason = "bench scaffolding: .unwrap() panics on unexpected failure are the right behavior"
)]

use criterion::{black_box, criterion_group, criterion_main, Criterion};

use cellgov_core::commit::{CommitContext, CommitPipeline};
use cellgov_core::registry::UnitRegistry;
use cellgov_dma::{DmaQueue, FixedLatency};
use cellgov_effects::{Effect, FaultKind, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, LocalDiagnostics, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_sync::{MailboxRegistry, ReservationTable, SignalRegistry};
use cellgov_time::{GuestTicks, InstructionCost};

fn make_write_effect(addr: u64, data: &[u8]) -> Effect {
    Effect::shared_write(
        ByteRange::new(GuestAddr::new(addr), data.len() as u64).unwrap(),
        WritePayload::new(data.to_vec()),
        UnitId::new(0),
        GuestTicks::ZERO,
    )
}

fn ten_writes() -> Vec<Effect> {
    (0..10)
        .map(|i| make_write_effect(i * 8, &[0xAB; 8]))
        .collect()
}

/// Builds a one-instruction step result at pc 0x1000.
///
/// The result is a budget yield, or a fault yield when `fault` is `Some`.
fn make_step_result(fault: Option<FaultKind>) -> ExecutionStepResult {
    match fault {
        None => ExecutionStepResult {
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            ..ExecutionStepResult::yielded(YieldReason::BudgetExhausted, InstructionCost::ONE)
        },
        Some(kind) => ExecutionStepResult {
            yield_reason: YieldReason::Fault,
            consumed_cost: InstructionCost::ONE,
            local_diagnostics: LocalDiagnostics::with_pc(0x1000),
            fault: Some(kind),
            syscall_args: None,
        },
    }
}

/// Registers the criterion bench `id`.
///
/// Each iteration commits one step result and `effects`.
fn bench_commit(c: &mut Criterion, id: &str, effects: Vec<Effect>, fault: Option<FaultKind>) {
    let mut pipeline = CommitPipeline::new();
    let result = make_step_result(fault);
    let latency = FixedLatency::new(10);

    c.bench_function(id, |b| {
        let mut mem = GuestMemory::new(4096);
        let mut units = UnitRegistry::new();
        let mut mailboxes = MailboxRegistry::new();
        let mut signals = SignalRegistry::new();
        let mut dma = DmaQueue::new();
        let mut reservations = ReservationTable::new();
        let mut flip = cellgov_core::rsx::flip::RsxFlipState::new();
        let mut label_writes = 0u64;
        b.iter(|| {
            let mut ctx = CommitContext {
                space: 0,
                memory: &mut mem,
                units: &mut units,
                mailboxes: &mut mailboxes,
                signals: &mut signals,
                dma_queue: &mut dma,
                dma_latency: &latency,
                now: GuestTicks::ZERO,
                reservations: &mut reservations,
                rsx_label_base: 0,
                rsx_flip: &mut flip,
                rsx_label_writes_committed: &mut label_writes,
                tap: None,
            };
            pipeline
                .process(black_box(&result), black_box(&effects), &mut ctx)
                .unwrap()
        })
    });
}

fn bench_commit_0_effects(c: &mut Criterion) {
    bench_commit(c, "commit_step/0_effects", vec![], None);
}

fn bench_commit_1_effect(c: &mut Criterion) {
    let write = make_write_effect(0x100, &[0xDE, 0xAD, 0xBE, 0xEF]);
    bench_commit(c, "commit_step/1_effect", vec![write], None);
}

fn bench_commit_10_effects(c: &mut Criterion) {
    bench_commit(c, "commit_step/10_effects", ten_writes(), None);
}

fn bench_commit_fault_discard(c: &mut Criterion) {
    let fault = FaultKind::Guest(0x0106_0000);
    bench_commit(c, "commit_step/fault_discard_10", ten_writes(), Some(fault));
}

criterion_group!(
    commit_benches,
    bench_commit_0_effects,
    bench_commit_1_effect,
    bench_commit_10_effects,
    bench_commit_fault_discard,
);

criterion_main!(commit_benches);
