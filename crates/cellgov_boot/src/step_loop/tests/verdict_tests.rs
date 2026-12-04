//! Step-verdict classification and RSX-write checkpoint detection.

use super::*;
use cellgov_exec::ExecutionStepResult;
use cellgov_mem::MemError;
use manifest::CheckpointTrigger;

type Commit = Result<CommitOutcome, CommitError>;

fn ok_commit() -> Commit {
    Ok(CommitOutcome::default())
}

fn rsx_checkpoint_err() -> Commit {
    Err(CommitError::Memory(MemError::ReservedWrite {
        addr: 0xC000_0040,
        region: "rsx",
    }))
}

fn spu_reserved_err() -> Commit {
    Err(CommitError::Memory(MemError::ReservedWrite {
        addr: 0xE000_0000,
        region: "spu_reserved",
    }))
}

fn other_commit_err() -> Commit {
    Err(CommitError::PayloadLengthMismatch { effect_index: 0 })
}

fn ok_step() -> ExecutionStepResult {
    ExecutionStepResult::yielded(
        cellgov_exec::YieldReason::BudgetExhausted,
        cellgov_time::InstructionCost::ZERO,
    )
}

fn faulted_step() -> ExecutionStepResult {
    ExecutionStepResult {
        yield_reason: cellgov_exec::YieldReason::Fault,
        consumed_cost: cellgov_time::InstructionCost::ZERO,
        local_diagnostics: cellgov_exec::LocalDiagnostics::empty(),
        fault: Some(cellgov_effects::FaultKind::Guest(
            cellgov_ppu::FAULT_PROGRAM | 0x0800,
        )),
        syscall_args: None,
    }
}

/// One `rsx_write_checkpoint_addr` case: name, trigger, commit result, expected address.
type CheckpointCase = (&'static str, CheckpointTrigger, fn() -> Commit, Option<u64>);

const CHECKPOINT_CASES: &[CheckpointCase] = &[
    (
        "fires on a reserved write to rsx",
        CheckpointTrigger::FirstRsxWrite,
        rsx_checkpoint_err,
        Some(0xC000_0040),
    ),
    (
        "ignores other reserved regions",
        CheckpointTrigger::FirstRsxWrite,
        spu_reserved_err,
        None,
    ),
    (
        "inert for the process-exit trigger",
        CheckpointTrigger::ProcessExit,
        rsx_checkpoint_err,
        None,
    ),
    (
        "ignores a successful commit",
        CheckpointTrigger::FirstRsxWrite,
        ok_commit,
        None,
    ),
    (
        "ignores non-memory commit errors",
        CheckpointTrigger::FirstRsxWrite,
        other_commit_err,
        None,
    ),
];

#[test]
fn rsx_checkpoint_addr_matches_each_case() {
    assert_eq!(CHECKPOINT_CASES.len(), 5);
    for &(name, trigger, commit, expected) in CHECKPOINT_CASES {
        let commit = commit();
        assert_eq!(
            rsx_write_checkpoint_addr(trigger, &commit),
            expected,
            "case `{name}`: trigger {trigger:?}, commit {commit:?}"
        );
    }
}

/// One `classify_step_outcome` case. `pc` overwrites the step's
/// diagnostic PC before the call.
struct ClassifyCase {
    name: &'static str,
    step: fn() -> ExecutionStepResult,
    pc: Option<u64>,
    commit: fn() -> Commit,
    trigger: CheckpointTrigger,
    target: Option<u64>,
    expected: StepVerdict,
}

const CLASSIFY_CASES: &[ClassifyCase] = &[
    ClassifyCase {
        name: "continue on a clean step and commit",
        step: ok_step,
        pc: None,
        commit: ok_commit,
        trigger: CheckpointTrigger::ProcessExit,
        target: None,
        expected: StepVerdict::Continue,
    },
    ClassifyCase {
        name: "commit fault on a non-checkpoint error",
        step: ok_step,
        pc: None,
        commit: other_commit_err,
        trigger: CheckpointTrigger::FirstRsxWrite,
        target: None,
        expected: StepVerdict::CommitFault,
    },
    ClassifyCase {
        name: "commit fault wins over a step fault",
        step: faulted_step,
        pc: None,
        commit: other_commit_err,
        trigger: CheckpointTrigger::FirstRsxWrite,
        target: None,
        expected: StepVerdict::CommitFault,
    },
    ClassifyCase {
        name: "step fault wins over a reached PC",
        step: faulted_step,
        pc: Some(0x1000),
        commit: ok_commit,
        trigger: CheckpointTrigger::ProcessExit,
        target: Some(0x1000),
        expected: StepVerdict::StepFault,
    },
    ClassifyCase {
        name: "rsx checkpoint fires under the first-rsx-write trigger",
        step: ok_step,
        pc: None,
        commit: rsx_checkpoint_err,
        trigger: CheckpointTrigger::FirstRsxWrite,
        target: None,
        expected: StepVerdict::RsxCheckpoint(0xC000_0040),
    },
    ClassifyCase {
        name: "rsx checkpoint demotes to a commit fault under another trigger",
        step: ok_step,
        pc: None,
        commit: rsx_checkpoint_err,
        trigger: CheckpointTrigger::ProcessExit,
        target: None,
        expected: StepVerdict::CommitFault,
    },
    ClassifyCase {
        name: "PC reached when no fault and no checkpoint",
        step: ok_step,
        pc: Some(0x4000),
        commit: ok_commit,
        trigger: CheckpointTrigger::ProcessExit,
        target: Some(0x4000),
        expected: StepVerdict::PcReached(0x4000),
    },
    ClassifyCase {
        name: "PC target mismatch continues",
        step: ok_step,
        pc: Some(0x4000),
        commit: ok_commit,
        trigger: CheckpointTrigger::ProcessExit,
        target: Some(0x5000),
        expected: StepVerdict::Continue,
    },
];

#[test]
fn classify_step_outcome_matches_each_case() {
    assert_eq!(CLASSIFY_CASES.len(), 8);
    for case in CLASSIFY_CASES {
        let mut step = (case.step)();
        step.local_diagnostics.pc = case.pc;
        let commit = (case.commit)();
        assert_eq!(
            classify_step_outcome(&step, &commit, case.trigger, case.target),
            case.expected,
            "case `{}`: step {step:?}, commit {commit:?}, trigger {:?}, target {:?}",
            case.name,
            case.trigger,
            case.target
        );
    }
}
