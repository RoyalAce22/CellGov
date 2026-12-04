//! A PPU store that faults at the store, classified against the RSX
//! checkpoint.

use super::*;
use cellgov_exec::{DataAccessFault, ExecutionStepResult};
use manifest::CheckpointTrigger;

fn store_fault(addr: u64, refused_by: Option<&'static str>) -> ExecutionStepResult {
    let mut diag = cellgov_exec::LocalDiagnostics::empty();
    diag.pc = Some(0x1_0000);
    diag.faulting_ea = Some(addr);
    diag.data_access = Some(DataAccessFault {
        store: true,
        refused_by,
    });
    // The DSISR store bit, plus the protection bit for a refusing region
    // or the no-translation bit for an unmapped address.
    let detail = if refused_by.is_some() { 0x0A00 } else { 0x4200 };
    ExecutionStepResult {
        yield_reason: cellgov_exec::YieldReason::Fault,
        consumed_cost: cellgov_time::InstructionCost::ZERO,
        local_diagnostics: diag,
        fault: Some(cellgov_effects::FaultKind::Guest(
            cellgov_ppu::FAULT_DATA_STORAGE | detail,
        )),
        syscall_args: None,
    }
}

fn classify(step: &ExecutionStepResult, trigger: CheckpointTrigger) -> StepVerdict {
    classify_step_outcome(step, &Ok(CommitOutcome::default()), trigger, None)
}

/// One store-fault case: name, faulting address, refusing region, trigger, expected verdict.
type StoreCase = (
    &'static str,
    u64,
    Option<&'static str>,
    CheckpointTrigger,
    StepVerdict,
);

const STORE_CASES: &[StoreCase] = &[
    (
        "a store refused by the rsx region is the checkpoint",
        0xC000_0040,
        Some("rsx"),
        CheckpointTrigger::FirstRsxWrite,
        StepVerdict::RsxCheckpoint(0xC000_0040),
    ),
    (
        "a store refused by the control block is the checkpoint",
        0x4000_0040,
        Some(crate::prepare::RSX_CONTROL_REGION),
        CheckpointTrigger::FirstRsxWrite,
        StepVerdict::RsxCheckpoint(0x4000_0040),
    ),
    (
        "a store refused by the rsx region faults under another trigger",
        0xC000_0040,
        Some("rsx"),
        CheckpointTrigger::ProcessExit,
        StepVerdict::StepFault,
    ),
    (
        "a store refused by another region faults",
        0xE000_0000,
        Some("spu_reserved"),
        CheckpointTrigger::FirstRsxWrite,
        StepVerdict::StepFault,
    ),
    (
        "a store to an unmapped address faults",
        0xC000_0040,
        None,
        CheckpointTrigger::FirstRsxWrite,
        StepVerdict::StepFault,
    ),
];

#[test]
fn a_store_fault_classifies_as_each_case_expects() {
    assert_eq!(STORE_CASES.len(), 5);
    for (name, addr, refused_by, trigger, expected) in STORE_CASES {
        assert_eq!(
            &classify(&store_fault(*addr, *refused_by), *trigger),
            expected,
            "case `{name}`: addr {addr:#x}, refused by {refused_by:?}, trigger {trigger:?}"
        );
    }
}

#[test]
fn a_load_record_never_names_the_checkpoint() {
    let mut step = store_fault(0xC000_0040, Some("rsx"));
    step.local_diagnostics.data_access = Some(DataAccessFault {
        store: false,
        refused_by: Some("rsx"),
    });
    assert_eq!(
        classify(&step, CheckpointTrigger::FirstRsxWrite),
        StepVerdict::StepFault
    );
}
