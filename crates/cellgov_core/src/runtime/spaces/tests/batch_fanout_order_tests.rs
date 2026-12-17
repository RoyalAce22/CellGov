//! The sibling check of a batch into shared views runs after the commit
//! pipeline's own checks, over every write the pipeline staged.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus, YieldReason};
use cellgov_mem::{GuestMemory, MemError, PageSize};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use super::batch_settle_tests::{
    bytes_in, range, record_windows, refuse_any, refuse_both, S1, SEG_SIZE, W1, W2, WORD,
};
use crate::commit::CommitError;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::UnsettledHostWrite;

/// The shape of one effect of the batch [`Emitter`] commits.
#[derive(Clone, Copy)]
enum Store {
    /// A 4-byte `SharedWriteIntent` of 7 at the address.
    Shared(u64),
    /// A 4-byte `ConditionalStore` of 7 at the address.
    Conditional(u64),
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
                Store::Shared(addr) => Effect::shared_write(
                    range(addr, 4),
                    WritePayload::new(vec![7; 4]),
                    self.id,
                    GuestTicks::ZERO,
                ),
                Store::Conditional(addr) => Effect::ConditionalStore {
                    range: range(addr, 4),
                    bytes: WritePayload::new(vec![7; 4]),
                    source: self.id,
                    source_time: GuestTicks::ZERO,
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

#[test]
fn a_same_space_sibling_no_file_settles_with_a_conditional_store_lands_no_write() {
    let mut boot = GuestMemory::new(0x100);
    record_windows(&mut boot, &[W1, W2], refuse_both);
    let in_w2 = W2.real + 0x100;
    boot.install_region(in_w2, 0x10, "plain", PageSize::Page4K)
        .expect("a range outside every region");
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let (view, sibling) = (0x5000, W1.real + 0x100);
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[
            (AddressSpaceId::BOOT, view),
            (AddressSpaceId::BOOT, sibling),
        ],
    )
    .expect("two views of one fresh key");

    commit_stores(
        &mut rt,
        vec![Store::Shared(view), Store::Conditional(in_w2)],
    )
    .expect("the batch commits nothing");

    for addr in [view, sibling, in_w2] {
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
            addr: sibling,
            register_file: WORD,
            owners: 1,
        })
    );
}
