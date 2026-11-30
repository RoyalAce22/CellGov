//! A run-stopping refusal ends the scenario run with every transfer that
//! was still queued unlanded in the final memory.

use super::*;
use crate::world::DmaSubmitter;
use cellgov_core::UnsettledHostWrite;
use cellgov_effects::{Effect, MailboxMessage};
use cellgov_exec::{
    ExecutionContext, ExecutionStepResult, ExecutionUnit, LocalDiagnostics, UnitStatus, YieldReason,
};
use cellgov_lv1::HypercallRefusal;
use cellgov_mem::{
    DmaView, DmaWindow, DmaWindowChange, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_sync::MailboxId;
use cellgov_time::{Budget, InstructionCost};
use cellgov_trace::HostWriter;

/// An unmodelled span above the memory, with one register word in it.
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

/// An address inside [`WINDOW`].
const INSIDE: u64 = WINDOW.real + 0x100;

/// The source of the DMA put, and its destination; both lie outside
/// [`WINDOW`], so the put settles.
const SOURCE: u64 = 0x100;
const PLAIN: u64 = 0x3000;

/// The bytes the put carries.
const CARRIED: [u8; 4] = [0xCD; 4];

/// The address of the scripted `sc`.
const PC: u64 = 0x200;

fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A rule that takes a store of 1 only: it makes the register word a known
/// 1 and records the generation of [`WINDOW`].
fn record(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let Some((_, generation)) = dma.window_generation(1, 1, WINDOW.bus_address) else {
        return false;
    };
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    words[1] = RegisterWord::known(generation as u32);
    true
}

/// Settles no change that ends the generation its record names.
fn refuse(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    let ended = change.ended;
    !(words[1].value != 0 && ended.contains(&u64::from(words[1].value)))
}

/// Maps [`WINDOW`] and declares one register file whose record names its
/// generation and whose expiry refuses to end it.
fn seed(mem: &mut GuestMemory) {
    mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
        .expect("no register file is declared yet");
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the memory");
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 1, record, Some(refuse))
        .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(store.drain_into(mem), Ok(1), "the store records the window");
}

/// A mailbox that no unit registers.
const UNREGISTERED: MailboxId = MailboxId::new(9);

/// Runs one step without effects, then yields one system call with
/// `args` at privilege level `lev` on every later step. With `refused`,
/// the batch of each call step also sends to [`UNREGISTERED`], so the
/// pipeline refuses it.
#[derive(Clone)]
struct LateCaller {
    id: UnitId,
    args: [u64; 9],
    lev: u8,
    refused: bool,
    steps: u64,
}

impl ExecutionUnit for LateCaller {
    type Snapshot = u64;

    fn unit_id(&self) -> UnitId {
        self.id
    }

    fn status(&self) -> UnitStatus {
        UnitStatus::Runnable
    }

    fn run_until_yield(
        &mut self,
        budget: Budget,
        _ctx: &ExecutionContext<'_>,
        effects: &mut Vec<Effect>,
    ) -> ExecutionStepResult {
        self.steps += 1;
        let consumed_cost = InstructionCost::new(budget.raw());
        if self.steps == 1 {
            return ExecutionStepResult {
                yield_reason: YieldReason::BudgetExhausted,
                consumed_cost,
                local_diagnostics: LocalDiagnostics::empty(),
                fault: None,
                syscall_args: None,
            };
        }
        if self.refused {
            effects.push(Effect::MailboxSend {
                mailbox: UNREGISTERED,
                message: MailboxMessage::new(1),
                source: self.id,
            });
        }
        ExecutionStepResult {
            yield_reason: YieldReason::Syscall,
            consumed_cost,
            local_diagnostics: LocalDiagnostics::with_pc_lr_syscall_lev(PC, 0, self.lev),
            fault: None,
            syscall_args: Some(self.args),
        }
    }

    fn snapshot(&self) -> u64 {
        self.steps
    }
}

/// Runs a [`DmaSubmitter`] of [`CARRIED`] from [`SOURCE`] to [`PLAIN`]
/// beside a [`LateCaller`] of `args` at `lev`, over the seeded window.
fn run_with_late_call(args: [u64; 9], lev: u8) -> ScenarioResult {
    run_with_late_call_refused(args, lev, false)
}

/// [`run_with_late_call`], with the call steps' batches refused when
/// `refused` is set.
fn run_with_late_call_refused(args: [u64; 9], lev: u8, refused: bool) -> ScenarioResult {
    let fixture = ScenarioFixture::builder()
        .memory_size(0x4000)
        .budget(Budget::new(1))
        .max_steps(50)
        .seed_memory(seed)
        .register(move |rt| {
            rt.register_unit_with(|id| {
                DmaSubmitter::new(id, range(SOURCE, 4), range(PLAIN, 4), CARRIED.to_vec())
            });
            rt.register_unit_with(|id| LateCaller {
                id,
                args,
                lev,
                refused,
                steps: 0,
            });
        })
        .build();
    run(fixture)
}

fn bytes(result: &ScenarioResult, addr: u64) -> [u8; 4] {
    let at = addr as usize;
    result.final_memory[at..at + 4]
        .try_into()
        .expect("a four-byte slice")
}

#[test]
fn an_unsettled_host_write_stop_leaves_a_queued_put_unlanded_in_the_final_memory() {
    let mut args = [0u64; 9];
    args[0] = cellgov_ps3_abi::lv2::syscall::TIME_GET_CURRENT_TIME;
    args[1] = INSIDE;
    args[2] = INSIDE + 8;
    let result = run_with_late_call(args, 0);
    assert_eq!(
        result.outcome,
        ScenarioOutcome::HostWriteUnsettled(UnsettledHostWrite {
            writer: HostWriter::Lv2Effect,
            space: AddressSpaceId::BOOT,
            addr: INSIDE,
            register_file: WORD,
            owners: 1,
        })
    );
    assert_eq!(
        bytes(&result, SOURCE),
        CARRIED,
        "the submitter's batch landed"
    );
    assert_eq!(bytes(&result, PLAIN), [0; 4]);
}

#[test]
fn a_hypercall_refusal_stop_leaves_a_queued_put_unlanded_in_the_final_memory() {
    // Neither copy of lv1call.h lists 5.
    let args = [5u64; 9];
    let result = run_with_late_call(args, 1);
    assert_eq!(
        result.outcome,
        ScenarioOutcome::HypercallRefused(HypercallRefusal::Unmodelled {
            number: 5,
            unit: UnitId::new(1),
            pc: PC,
        })
    );
    assert_eq!(
        bytes(&result, SOURCE),
        CARRIED,
        "the submitter's batch landed"
    );
    assert_eq!(bytes(&result, PLAIN), [0; 4]);
}

#[test]
fn a_refused_commit_of_a_call_step_leaves_a_queued_put_unlanded() {
    // Neither copy of lv1call.h lists 5, so a dispatch would refuse.
    let args = [5u64; 9];
    let result = run_with_late_call_refused(args, 1, true);
    assert_eq!(
        result.outcome,
        ScenarioOutcome::CommitRefused(CommitError::UnknownMailbox {
            effect_index: 0,
            mailbox: UNREGISTERED,
        })
    );
    assert_eq!(
        bytes(&result, SOURCE),
        CARRIED,
        "the submitter's batch landed"
    );
    assert_eq!(bytes(&result, PLAIN), [0; 4]);
}
