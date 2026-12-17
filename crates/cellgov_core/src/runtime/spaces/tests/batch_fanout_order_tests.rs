//! The sibling check of a batch into shared views runs after the commit
//! pipeline's own checks, over every write the pipeline staged.

use std::cell::RefCell;
use std::rc::Rc;

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{DmaView, GuestMemory, MemError, RegisterRule, RegisterStore, RegisterWord};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use super::batch_drain_tests::record_or_clear;
use super::batch_settle_tests::{
    bytes_in, range, record, record_windows, record_windows_with, refuse_any, S1, SEG_SIZE, W1,
    WORD,
};
use crate::commit::CommitError;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::{RuntimeTap, UnsettledHostWrite};

/// The shape of one effect of the batch [`Emitter`] commits.
#[derive(Clone, Copy)]
enum Store {
    /// A 4-byte `SharedWriteIntent` of 7 at the address.
    Shared(u64),
    /// A 4-byte `SharedWriteIntent` of the byte at the address.
    SharedOf(u64, u8),
    /// A 4-byte `ConditionalStore` of 7 at the address.
    Conditional(u64),
    /// A 4-byte `RsxLabelWrite` of 7 at the address, with no label base.
    Label(u64),
}

impl Store {
    /// The byte that the store writes: its own for `SharedOf`, else 7.
    fn byte(self) -> u8 {
        match self {
            Store::SharedOf(_, byte) => byte,
            _ => 7,
        }
    }
}

/// Commits one batch of the stores in `stores`, in order.
#[derive(Clone)]
struct Emitter {
    id: UnitId,
    stores: Vec<Store>,
}

impl ExecutionUnit for Emitter {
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
        for &store in &self.stores {
            effects.push(match store {
                Store::Shared(addr) | Store::SharedOf(addr, _) => Effect::shared_write(
                    range(addr, 4),
                    WritePayload::new(vec![store.byte(); 4]),
                    self.id,
                    GuestTicks::ZERO,
                ),
                Store::Conditional(addr) => Effect::ConditionalStore {
                    range: range(addr, 4),
                    bytes: WritePayload::new(vec![7; 4]),
                    source: self.id,
                    source_time: GuestTicks::ZERO,
                },
                Store::Label(addr) => Effect::RsxLabelWrite {
                    offset: u32::try_from(addr).expect("a label address below 4 GiB"),
                    value: 0x0707_0707,
                },
            });
        }
        ExecutionStepResult::spent(YieldReason::BudgetExhausted, budget)
    }

    fn snapshot(&self) {}
}

/// Steps the one emitter of `stores` and commits its batch.
fn commit_stores(rt: &mut Runtime, stores: Vec<Store>) -> Result<(), CommitError> {
    rt.register_unit_with(|id| Emitter { id, stores });
    let mut step = rt.step().expect("the emitter's step");
    rt.commit_step(&mut step).map(|_| ())
}

/// A runtime whose space 1 holds a register file that settles no write
/// into `W1`, with a view of one segment at `boot_view` in space 0 and
/// inside `W1` in space 1. Returns the space 1 view.
fn refusing_sibling_in_space_1(rt: &mut Runtime, boot_view: u64) -> u64 {
    let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
    record_windows(&mut child, &[W1], refuse_any);
    rt.create_address_space_with(S1, child)
        .expect("a fresh space id");
    let inside = W1.real + 0x100;
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[(AddressSpaceId::BOOT, boot_view), (S1, inside)],
    )
    .expect("two views of one fresh key");
    inside
}

/// One batch through a view in space 0 that the drain refuses, beside a
/// sibling in space 1 that no register file settles.
struct OwnRefusalCase {
    name: &'static str,
    view: u64,
    stores: Vec<Store>,
    refusal: MemError,
}

#[test]
fn an_own_drain_refusal_beats_a_refused_sibling_in_another_space() {
    let (in_w1, outside) = (W1.real + 0x100, 0x2_0000);
    let cases = [
        OwnRefusalCase {
            name: "a refused register store",
            view: outside,
            stores: vec![Store::Shared(outside), Store::Shared(WORD)],
            refusal: MemError::RegisterStoreRefused { real: WORD },
        },
        OwnRefusalCase {
            name: "a write no file settles",
            view: in_w1,
            stores: vec![Store::Shared(in_w1)],
            refusal: MemError::RegisterChangeUnsettled {
                real: WORD,
                addr: in_w1,
            },
        },
    ];
    for case in cases {
        let mut boot = GuestMemory::new(0x100);
        record_windows(&mut boot, &[W1], refuse_any);
        let mut rt = Runtime::new(boot, Budget::new(100), 100);
        let sibling = refusing_sibling_in_space_1(&mut rt, case.view);

        let refused = commit_stores(&mut rt, case.stores);

        assert_eq!(
            refused,
            Err(CommitError::Memory(case.refusal)),
            "{}",
            case.name
        );
        assert_eq!(rt.unsettled_host_write(), None, "{}", case.name);
        assert_eq!(
            bytes_in(&rt, AddressSpaceId::BOOT, case.view),
            [0; 4],
            "{}",
            case.name
        );
        assert_eq!(bytes_in(&rt, S1, sibling), [0; 4], "{}", case.name);
    }
}

#[test]
fn an_out_of_range_effect_beats_a_refused_sibling_of_an_earlier_write() {
    let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(100), 100);
    let view = 0x2_0000;
    let sibling = refusing_sibling_in_space_1(&mut rt, view);
    let unmapped = 0x9_0000;

    let refused = commit_stores(&mut rt, vec![Store::Shared(view), Store::Shared(unmapped)]);

    assert_eq!(refused, Err(CommitError::OutOfRange { effect_index: 1 }));
    assert_eq!(rt.unsettled_host_write(), None);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view), [0; 4]);
    assert_eq!(bytes_in(&rt, S1, sibling), [0; 4]);
}

/// A view in space 0 outside every window, and its sibling in space 0
/// inside `W1`.
const VIEW: u64 = 0x5000;
const SIBLING: u64 = W1.real + 0x100;

/// As [`record`] for any store but 1. A store of 1 clears the record
/// words.
fn clear_or_record(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let value = u32::from(store.value != 1);
    if value == 0 {
        return record_or_clear(words, index, RegisterStore { value, ..store }, dma);
    }
    record(words, index, RegisterStore { value, ..store }, dma)
}

/// As [`record`] when `W1` holds the bytes of a [`Store`] at
/// [`SIBLING`]. Any other store clears the record words.
fn record_if_sibling_written(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    let sibling = W1.bus_address + (SIBLING - W1.real);
    let written = dma.read_be_u32(W1.bus, W1.device, sibling) == Some(0x0707_0707);
    let value = u32::from(written);
    record_or_clear(words, index, RegisterStore { value, ..store }, dma)
}

/// One batch through [`VIEW`] whose sibling a file refuses.
struct RefusedSiblingCase {
    name: &'static str,
    rule: RegisterRule,
    stores: Vec<Store>,
}

#[test]
fn a_same_space_sibling_a_file_refuses_where_the_drain_lands_it_lands_no_write() {
    let cases = [
        RefusedSiblingCase {
            name: "a conditional store after the source clears the record",
            rule: record_or_clear,
            stores: vec![Store::Shared(VIEW), Store::Conditional(WORD)],
        },
        RefusedSiblingCase {
            name: "a label write lands its sibling before the store clears the record",
            rule: record_or_clear,
            stores: vec![
                Store::Label(VIEW),
                Store::Conditional(WORD),
                Store::Shared(VIEW),
            ],
        },
        RefusedSiblingCase {
            name: "a store records after it reads the sibling of an earlier write",
            rule: record_if_sibling_written,
            stores: vec![
                Store::Shared(VIEW),
                Store::Shared(WORD),
                Store::Shared(VIEW),
            ],
        },
    ];
    for case in cases {
        let mut boot = GuestMemory::new(0x100);
        record_windows_with(&mut boot, &[W1], case.rule, refuse_any);
        let mut rt = Runtime::new(boot, Budget::new(100), 100);
        rt.register_shared_mapping(
            1,
            SEG_SIZE,
            &[
                (AddressSpaceId::BOOT, VIEW),
                (AddressSpaceId::BOOT, SIBLING),
            ],
        )
        .expect("two views of one fresh key");

        commit_stores(&mut rt, case.stores).expect("the batch commits nothing");

        for addr in [VIEW, SIBLING] {
            assert_eq!(
                bytes_in(&rt, AddressSpaceId::BOOT, addr),
                [0; 4],
                "{}: 0x{addr:x}",
                case.name
            );
        }
        assert_eq!(
            rt.unsettled_host_write(),
            Some(UnsettledHostWrite {
                writer: HostWriter::SharedViewFanout,
                space: AddressSpaceId::BOOT,
                addr: SIBLING,
                register_file: WORD,
                owners: 1,
            }),
            "{}",
            case.name
        );
    }
}

/// Keeps the address and the bytes of each write that the runtime
/// reports to the tap, in report order.
struct Tapped(Rc<RefCell<Vec<TappedWrite>>>);

/// The space, the address and the bytes of one write that the tap got.
type TappedWrite = (u32, u64, Vec<u8>);

impl RuntimeTap for Tapped {
    fn write(&mut self, space: u32, addr: u64, bytes: &[u8]) {
        self.0.borrow_mut().push((space, addr, bytes.to_vec()));
    }
}

/// One batch through [`VIEW`] whose sibling a file settles where the
/// drain lands it.
struct LandedSiblingCase {
    name: &'static str,
    rule: RegisterRule,
    stores: Vec<Store>,
    /// The byte that both views hold after the batch.
    byte: u8,
    /// The value of the register word after the batch.
    word: u32,
    /// The address and the byte of each 4-byte write in space 0 that
    /// the tap gets, in the order that the writes land.
    tapped: Vec<(u64, u8)>,
}

#[test]
fn a_same_space_sibling_a_file_settles_where_the_drain_lands_it_lands() {
    let cases = [
        LandedSiblingCase {
            name: "a conditional store clears the record",
            rule: record_or_clear,
            stores: vec![Store::Conditional(WORD), Store::Shared(VIEW)],
            byte: 7,
            word: 0x0707_0707,
            tapped: vec![(WORD, 7), (VIEW, 7), (SIBLING, 7)],
        },
        LandedSiblingCase {
            name: "a label write lands its sibling after the store",
            rule: record_or_clear,
            stores: vec![
                Store::Conditional(WORD),
                Store::Label(VIEW),
                Store::Shared(VIEW),
            ],
            byte: 7,
            word: 0x0707_0707,
            tapped: vec![(WORD, 7), (VIEW, 7), (SIBLING, 7), (VIEW, 7), (SIBLING, 7)],
        },
        LandedSiblingCase {
            name: "a store after the source turns the record on",
            rule: clear_or_record,
            stores: vec![Store::Shared(VIEW), Store::Shared(WORD)],
            byte: 7,
            word: 1,
            tapped: vec![(VIEW, 7), (SIBLING, 7), (WORD, 7)],
        },
        LandedSiblingCase {
            name: "a store reads the sibling of an earlier write",
            rule: record_if_sibling_written,
            stores: vec![Store::Shared(VIEW), Store::Shared(WORD)],
            byte: 7,
            word: 1,
            tapped: vec![(VIEW, 7), (SIBLING, 7), (WORD, 7)],
        },
        LandedSiblingCase {
            name: "the later of two stores through the two views wins in both",
            rule: record_or_clear,
            stores: vec![
                Store::Conditional(WORD),
                Store::Shared(VIEW),
                Store::SharedOf(SIBLING, 9),
            ],
            byte: 9,
            word: 0x0707_0707,
            tapped: vec![(WORD, 7), (VIEW, 7), (SIBLING, 7), (SIBLING, 9), (VIEW, 9)],
        },
    ];
    for case in cases {
        let mut boot = GuestMemory::new(0x100);
        record_windows_with(&mut boot, &[W1], case.rule, refuse_any);
        let mut rt = Runtime::new(boot, Budget::new(100), 100);
        rt.register_shared_mapping(
            1,
            SEG_SIZE,
            &[
                (AddressSpaceId::BOOT, VIEW),
                (AddressSpaceId::BOOT, SIBLING),
            ],
        )
        .expect("two views of one fresh key");
        let seen = Rc::new(RefCell::new(Vec::new()));
        rt.set_tap(Box::new(Tapped(Rc::clone(&seen))));

        commit_stores(&mut rt, case.stores).expect("the batch commits");

        assert_eq!(rt.unsettled_host_write(), None, "{}", case.name);
        let tapped: Vec<(u32, u64, Vec<u8>)> = case
            .tapped
            .iter()
            .map(|&(addr, byte)| (0, addr, vec![byte; 4]))
            .collect();
        assert_eq!(*seen.borrow(), tapped, "{}", case.name);
        for addr in [VIEW, SIBLING] {
            assert_eq!(
                bytes_in(&rt, AddressSpaceId::BOOT, addr),
                [case.byte; 4],
                "{}: 0x{addr:x}",
                case.name
            );
        }
        let boot = rt.space_memory(AddressSpaceId::BOOT).expect("space 0");
        assert_eq!(
            boot.register_word(WORD).map(|w| w.value),
            Some(case.word),
            "{}",
            case.name
        );
    }
}
