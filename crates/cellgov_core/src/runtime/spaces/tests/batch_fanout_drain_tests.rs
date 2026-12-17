//! The sibling check of a batch into shared views runs whenever the drain
//! settles the batch, though a file cannot settle its writes together.

use cellgov_mem::{DmaView, GuestMemory, RegisterStore, RegisterWord, StagedWrite, StagingMemory};
use cellgov_time::Budget;
use cellgov_trace::HostWriter;

use super::batch_settle_tests::{
    bytes_in, commit_writes, range, record, record_windows, record_windows_with, refuse_any, S1,
    SEG_SIZE, W1, WORD,
};
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::{StepError, UnsettledHostWrite};

/// As [`record`] for a store of 1. Any other store clears the record
/// words, so no later write ends a recorded generation.
pub(super) fn record_or_clear(
    words: &mut [RegisterWord],
    index: usize,
    store: RegisterStore,
    dma: DmaView<'_>,
) -> bool {
    if store.value == 1 {
        return record(words, index, store, dma);
    }
    words[0] = RegisterWord::known(store.value);
    words[1] = RegisterWord::known(0);
    words[2] = RegisterWord::known(0);
    true
}

#[test]
fn a_batch_the_drain_settles_but_no_file_settles_together_stops_at_its_refused_sibling() {
    let mut boot = GuestMemory::new(0x100);
    record_windows_with(&mut boot, &[W1], record_or_clear, refuse_any);
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
    record_windows(&mut child, &[W1], refuse_any);
    rt.create_address_space_with(S1, child)
        .expect("a fresh space id");
    let view = W1.real + 0x100;
    let sibling = view;
    rt.register_shared_mapping(1, SEG_SIZE, &[(AddressSpaceId::BOOT, view), (S1, sibling)])
        .expect("two views of one fresh key");
    let boot = rt.space_memory(AddressSpaceId::BOOT).expect("space 0");
    assert_eq!(
        boot.unsettled_by(&[range(WORD, 4), range(view, 4)], &[]),
        Some(WORD),
        "the writes judged together"
    );
    let mut drain = StagingMemory::new();
    drain.stage(StagedWrite::new(range(WORD, 4), &[7; 4]));
    drain.stage(StagedWrite::new(range(view, 4), &[7; 4]));
    assert_eq!(drain.check_drain(boot), Ok(()), "the writes in stage order");
    drain.clear();

    commit_writes(&mut rt, vec![WORD, view]).expect("the batch commits nothing");

    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view), [0; 4]);
    assert_eq!(bytes_in(&rt, S1, sibling), [0; 4]);
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space: S1,
            addr: sibling,
            register_file: WORD,
            owners: 1,
        })
    );
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
}

#[test]
fn a_same_space_sibling_after_a_store_that_clears_the_record_lands_with_no_stop() {
    let mut boot = GuestMemory::new(0x100);
    record_windows_with(&mut boot, &[W1], record_or_clear, refuse_any);
    let mut rt = Runtime::new(boot, Budget::new(100), 100);
    let (view, sibling) = (W1.real + 0x100, 0x3000);
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[
            (AddressSpaceId::BOOT, view),
            (AddressSpaceId::BOOT, sibling),
        ],
    )
    .expect("two views of one fresh key");
    let boot = rt.space_memory(AddressSpaceId::BOOT).expect("space 0");
    assert_eq!(
        boot.unsettled_by(&[range(sibling, 4), range(WORD, 4), range(view, 4)], &[]),
        Some(WORD),
        "the writes judged together"
    );

    commit_writes(&mut rt, vec![WORD, view]).expect("the batch commits");

    assert_eq!(rt.unsettled_host_write(), None);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view), [7; 4]);
    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, sibling), [7; 4]);
}
