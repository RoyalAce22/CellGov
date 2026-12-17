//! A guest batch into shared views lands no part of itself when a register
//! file cannot settle the sibling writes of the batch. A file judges a
//! sibling in the source space with its source write, in stage order.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{
    ByteRange, DmaView, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, MemError,
    RegisterExpiry, RegisterRule, RegisterStore, RegisterWord, StagedWrite, StagingMemory,
};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use crate::commit::CommitError;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::{StepError, UnsettledHostWrite};

const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
pub(super) const WORD: u64 = SPAN.0 + 0x10;

pub(super) const W1: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0x1000,
    length: 0x1000,
};

pub(super) const W2: DmaWindow = DmaWindow {
    bus_address: 0xD000_0000,
    real: 0x2000,
    ..W1
};

pub(super) const S1: AddressSpaceId = AddressSpaceId::new(1);
const S2: AddressSpaceId = AddressSpaceId::new(2);
pub(super) const SEG_SIZE: u64 = 0x40;

pub(super) fn range(addr: u64, len: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), len).expect("in-range test address")
}

/// A rule that takes a store of 1 only: it records the generation of
/// each window of `W1` and `W2` that is mapped.
pub(super) fn record(
    words: &mut [RegisterWord],
    _index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    if store.value != 1 {
        return false;
    }
    words[0] = RegisterWord::known(1);
    for (slot, window) in [W1, W2].into_iter().enumerate() {
        if let Some((_, generation)) = dma.window_generation(1, 1, window.bus_address) {
            words[1 + slot] = RegisterWord::known(generation as u32);
        }
    }
    true
}

fn ends(words: &[RegisterWord], slot: usize, ended: &[u64]) -> bool {
    words[slot].value != 0 && ended.contains(&u64::from(words[slot].value))
}

/// Settles no write into a recorded window.
pub(super) fn refuse_any(
    words: &mut [RegisterWord],
    change: &cellgov_mem::RegisterChange<'_>,
) -> bool {
    let ended = change.ended;
    !(ends(words, 1, ended) || ends(words, 2, ended))
}

/// Settles a write set unless it reaches both recorded windows.
pub(super) fn refuse_both(
    words: &mut [RegisterWord],
    change: &cellgov_mem::RegisterChange<'_>,
) -> bool {
    let ended = change.ended;
    !(ends(words, 1, ended) && ends(words, 2, ended))
}

/// Maps each window of `windows` in `mem`, declares one register file
/// with `expiry`, and records the windows with a store of 1.
pub(super) fn record_windows(mem: &mut GuestMemory, windows: &[DmaWindow], expiry: RegisterExpiry) {
    record_windows_with(mem, windows, record, expiry);
}

/// As [`record_windows`], with `rule` in place of [`record`]. `rule`
/// must take a store of 1.
pub(super) fn record_windows_with(
    mem: &mut GuestMemory,
    windows: &[DmaWindow],
    rule: RegisterRule,
    expiry: RegisterExpiry,
) {
    for &window in windows {
        mem.apply_dma_window_change(DmaWindowChange::Map(window))
            .expect("no register file is declared yet");
    }
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside every region");
    mem.declare_registers_with_record(&[(WORD, RegisterWord::UNKNOWN)], 2, rule, Some(expiry))
        .expect("an aligned word of the span");
    let mut store = StagingMemory::new();
    store.stage(StagedWrite::new(range(WORD, 4), &1u32.to_be_bytes()));
    assert_eq!(
        store.drain_into(mem),
        Ok(1),
        "the store records the windows"
    );
}

pub(super) fn bytes_in(rt: &Runtime, space: AddressSpaceId, addr: u64) -> Vec<u8> {
    rt.space_memory(space)
        .expect("a live space")
        .read(range(addr, 4))
        .expect("a mapped range")
        .to_vec()
}

/// Commits one batch of a 4-byte write of 7 at each address of `to`.
#[derive(Clone)]
struct Writer {
    id: UnitId,
    to: Vec<u64>,
}

impl ExecutionUnit for Writer {
    type Snapshot = ();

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
        for &addr in &self.to {
            effects.push(Effect::shared_write(
                range(addr, 4),
                WritePayload::new(vec![7; 4]),
                self.id,
                GuestTicks::ZERO,
            ));
        }
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

/// Steps the one writer of `to` and commits its batch.
pub(super) fn commit_writes(rt: &mut Runtime, to: Vec<u64>) -> Result<(), CommitError> {
    rt.register_unit_with(|id| Writer { id, to });
    let mut step = rt.step().expect("the writer's step");
    rt.commit_step(&mut step).map(|_| ())
}

/// Settles the first write that ends a window and sets the second record
/// word to 1. Settles no later such write.
fn settle_once(words: &mut [RegisterWord], change: &cellgov_mem::RegisterChange<'_>) -> bool {
    if change.ended.is_empty() {
        return true;
    }
    if words[2] == RegisterWord::known(1) {
        return false;
    }
    words[2] = RegisterWord::known(1);
    true
}

/// A batch of writes at `writes` in space 0, through the views of
/// `mappings`. A file of space 1 refuses the sibling at `refused`.
struct LaterSiblingCase {
    name: &'static str,
    expiry: RegisterExpiry,
    mappings: Vec<Vec<(AddressSpaceId, u64)>>,
    writes: Vec<u64>,
    refused: u64,
}

#[test]
fn a_batch_whose_later_write_has_a_sibling_no_file_settles_lands_no_write() {
    let (first, second) = (W1.real + 0x100, W1.real + 0x200);
    let cases = [
        LaterSiblingCase {
            name: "a file settles no sibling of the later write",
            expiry: refuse_any,
            mappings: vec![
                vec![(AddressSpaceId::BOOT, 0x2_0000), (S2, 0x5000)],
                vec![(AddressSpaceId::BOOT, 0x1_0000), (S1, first), (S2, 0x3000)],
            ],
            writes: vec![0x2_0000, 0x1_0000],
            refused: first,
        },
        LaterSiblingCase {
            name: "a file settles the first sibling and not the second",
            expiry: settle_once,
            mappings: vec![
                vec![(AddressSpaceId::BOOT, 0x2_0000), (S1, first)],
                vec![(AddressSpaceId::BOOT, 0x3_0000), (S1, second)],
            ],
            writes: vec![0x2_0000, 0x3_0000],
            refused: second,
        },
    ];
    for case in cases {
        let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(100), 100);
        let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
        record_windows(&mut child, &[W1], case.expiry);
        rt.create_address_space_with(S1, child)
            .expect("a fresh space id");
        rt.create_address_space(S2).expect("a fresh space id");
        for (key, views) in (1..).zip(&case.mappings) {
            rt.register_shared_mapping(key, SEG_SIZE, views)
                .expect("views of one fresh key");
        }

        commit_writes(&mut rt, case.writes).expect("the batch commits nothing");

        for &(space, addr) in case.mappings.iter().flatten() {
            assert_eq!(
                bytes_in(&rt, space, addr),
                [0; 4],
                "{}: {space:?} 0x{addr:x}",
                case.name
            );
        }
        assert_eq!(
            rt.unsettled_host_write(),
            Some(UnsettledHostWrite {
                writer: HostWriter::SharedViewFanout,
                space: S1,
                addr: case.refused,
                register_file: WORD,
                owners: 1,
            }),
            "{}",
            case.name
        );
        assert_eq!(
            rt.step().err(),
            Some(StepError::HostWriteUnsettled),
            "{}",
            case.name
        );
    }
}

#[test]
fn a_same_space_sibling_that_no_file_settles_with_the_source_write_lands_no_write() {
    let mut boot = GuestMemory::new(0x100);
    record_windows(&mut boot, &[W1, W2], refuse_both);
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let (view_a, view_b) = (W1.real + 0x100, W2.real + 0x100);
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[
            (AddressSpaceId::BOOT, view_a),
            (AddressSpaceId::BOOT, view_b),
        ],
    )
    .expect("two views of one fresh key");

    commit_writes(&mut rt, vec![view_a]).expect("the batch commits nothing");

    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view_a), [0; 4]);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view_b), [0; 4]);
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space: AddressSpaceId::BOOT,
            addr: view_b,
            register_file: WORD,
            owners: 1,
        })
    );
}

#[test]
fn a_same_space_stop_names_the_sibling_no_file_settles_and_not_an_earlier_one() {
    let mut boot = GuestMemory::new(0x100);
    record_windows(&mut boot, &[W1], refuse_any);
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let (first, settled) = (0x5000, 0x6000);
    let (second, refused) = (0x7000, W1.real + 0x100);
    for (key, views) in [(1, [first, settled]), (2, [second, refused])] {
        rt.register_shared_mapping(
            key,
            SEG_SIZE,
            &[
                (AddressSpaceId::BOOT, views[0]),
                (AddressSpaceId::BOOT, views[1]),
            ],
        )
        .expect("two views of one fresh key");
    }

    commit_writes(&mut rt, vec![first, second]).expect("the batch commits nothing");

    for addr in [first, settled, second, refused] {
        assert_eq!(
            bytes_in(&rt, AddressSpaceId::BOOT, addr),
            [0; 4],
            "0x{addr:x}"
        );
    }
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space: AddressSpaceId::BOOT,
            addr: refused,
            register_file: WORD,
            owners: 1,
        })
    );
}

#[test]
fn a_batch_whose_own_write_no_file_settles_gets_the_pipeline_refusal_and_no_stop() {
    let mut boot = GuestMemory::new(0x100);
    record_windows(&mut boot, &[W1], refuse_any);
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let inside = W1.real + 0x100;
    let outside = 0x3000;
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[
            (AddressSpaceId::BOOT, inside),
            (AddressSpaceId::BOOT, outside),
        ],
    )
    .expect("two views of one fresh key");

    let refused = commit_writes(&mut rt, vec![inside]);

    assert!(
        matches!(
            refused,
            Err(CommitError::Memory(MemError::RegisterChangeUnsettled {
                real: WORD,
                ..
            }))
        ),
        "{refused:?}"
    );
    assert_eq!(rt.unsettled_host_write(), None);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, inside), [0; 4]);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, outside), [0; 4]);
}
