//! A register word takes a store only from the commit of a guest store and
//! from a write of the hypervisor, such as a hypercall answer. Both run the
//! word's device rule. `Runtime::host_write` refuses the write of any other
//! mechanism to it.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionStepResult, YieldReason};
use cellgov_mem::{
    ByteRange, DmaView, FaultContext, GuestAddr, GuestMemory, MemError, PageSize, Region,
    RegisterStore, RegisterWord,
};
use cellgov_time::{Budget, GuestTicks, InstructionCost};
use cellgov_trace::{HostWriter, TraceReader, TraceRecord};

use crate::commit::{CommitContext, CommitPipeline};
use crate::runtime::RuntimeTap;

use super::*;

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;

const DECLARED: RegisterWord = RegisterWord {
    value: 0x10,
    known: 0xF0,
};

/// A rule that accepts every store and makes the stored word known.
fn take_value(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    _: DmaView<'_>,
) -> bool {
    words[index] = RegisterWord::known(store.value);
    true
}

/// Space 0 with a writable region and one register word in an unmodelled
/// span.
fn build() -> Runtime {
    let mut memory =
        GuestMemory::from_regions(vec![Region::new(0, 4096, "main", PageSize::Page64K)])
            .expect("one region");
    memory
        .declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    memory
        .declare_registers(&[(WORD, DECLARED)], take_value)
        .expect("an aligned word of the span");
    Runtime::new(memory, Budget::new(4), 100)
}

fn word_range() -> ByteRange {
    ByteRange::new(GuestAddr::new(WORD), 4).expect("in-range test address")
}

fn host_writes(rt: &Runtime) -> usize {
    TraceReader::new(rt.trace().bytes())
        .map(|r| r.expect("the runtime's own stream decodes"))
        .filter(|r| matches!(r, TraceRecord::HostWrite { .. }))
        .count()
}

#[test]
fn a_four_byte_host_write_to_a_register_word_is_refused_and_keeps_the_device_state() {
    let mut rt = build();
    let hash = rt.memory.content_hash();
    let written = rt.host_write(
        HostWriter::Lv2Effect,
        AddressSpaceId::BOOT,
        word_range(),
        &[0, 0, 0, 2],
        None,
    );
    assert!(
        matches!(
            written,
            Err(MemError::Unmapped(FaultContext { addr, .. })) if addr == WORD
        ),
        "{written:?}"
    );
    assert_eq!(rt.memory.register_word(WORD), Some(DECLARED));
    assert_eq!(rt.memory.content_hash(), hash);
    assert_eq!(host_writes(&rt), 0);
}

/// The store of `value` to the register word by a hypercall answer.
fn answer_store(value: u32) -> Effect {
    Effect::shared_write(
        word_range(),
        WritePayload::new(value.to_be_bytes().to_vec()),
        UnitId::new(0),
        GuestTicks::ZERO,
    )
}

/// The space, address and bytes of a write.
type TappedWrite = (u32, u64, Vec<u8>);

/// The writes that the runtime reports to its tap.
#[derive(Clone, Default)]
struct Tapped(Rc<RefCell<Vec<TappedWrite>>>);

impl RuntimeTap for Tapped {
    fn write(&mut self, space: u32, addr: u64, bytes: &[u8]) {
        self.0.borrow_mut().push((space, addr, bytes.to_vec()));
    }
}

#[test]
fn a_hypercall_answer_s_store_to_a_register_word_runs_the_device_rule() {
    let mut rt = build();
    let tapped = Tapped::default();
    rt.set_tap(Box::new(tapped.clone()));
    rt.land_hypervisor_writes(AddressSpaceId::BOOT, UnitId::new(0), &[answer_store(2)]);
    assert_eq!(rt.memory.register_word(WORD), Some(RegisterWord::known(2)));
    assert_eq!(host_writes(&rt), 1);
    assert_eq!(*tapped.0.borrow(), vec![(0, WORD, vec![0, 0, 0, 2])]);
}

#[test]
fn a_hypercall_answer_is_refused_at_its_first_effect_that_the_memory_does_not_take() {
    let mut memory = GuestMemory::new(4096);
    memory
        .declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside the region");
    memory
        .declare_registers(&[(WORD, DECLARED)], |_, _, store, _| store.value == 0x10)
        .expect("an aligned word of the span");
    let write = |addr: u64, bytes: &[u8]| {
        Effect::shared_write(
            ByteRange::new(GuestAddr::new(addr), bytes.len() as u64).expect("a test range"),
            WritePayload::new(bytes.to_vec()),
            UnitId::new(0),
            GuestTicks::ZERO,
        )
    };
    let plain = || write(0x100, &[0; 4]);
    let marker = Effect::TraceMarker {
        marker: 1,
        source: UnitId::new(0),
    };
    for (effects, refused) in [
        // No handler emits an effect that is not a write.
        (vec![plain(), marker], Some(1)),
        (vec![answer_store(0x10), plain(), plain()], None),
        (vec![plain(), answer_store(0x11)], Some(1)),
        (vec![write(WORD, &[0, 0])], Some(0)),
        (
            vec![answer_store(0x10), plain(), answer_store(0x10)],
            Some(2),
        ),
    ] {
        assert_eq!(
            refused_answer_effect(&memory, &effects),
            refused.map(|at: usize| &effects[at]),
            "{effects:?}"
        );
    }
}

#[test]
fn a_guest_store_to_a_register_word_runs_the_device_rule_through_the_commit() {
    let mut rt = build();
    let effects = vec![Effect::shared_write(
        word_range(),
        WritePayload::new(vec![0, 0, 0, 2]),
        UnitId::new(0),
        GuestTicks::ZERO,
    )];
    let result = ExecutionStepResult::yielded(YieldReason::Finished, InstructionCost::new(1));
    let mut rsx_label_writes = 0u64;
    let mut ctx = CommitContext {
        space: 0,
        memory: &mut rt.memory,
        units: &mut rt.registry,
        mailboxes: &mut rt.mailbox_registry,
        signals: &mut rt.signal_registry,
        dma_queue: &mut rt.dma_queue,
        dma_latency: rt.dma_latency.as_ref(),
        now: GuestTicks::ZERO,
        reservations: &mut rt.reservations,
        rsx_label_base: 0,
        rsx_flip: &mut rt.rsx_flip,
        rsx_label_writes_committed: &mut rsx_label_writes,
        tap: None,
    };
    let outcome = CommitPipeline::new()
        .process(&result, &effects, &mut ctx)
        .expect("the device accepts the store");
    assert_eq!(outcome.writes_committed, 1);
    assert_eq!(rt.memory.register_word(WORD), Some(RegisterWord::known(2)));
}
