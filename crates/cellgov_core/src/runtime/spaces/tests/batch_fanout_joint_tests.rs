//! A file judges the siblings of one shared write together. A sibling over
//! bytes a device owns stops the run by name, before any of the batch lands.

use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, RegisterStore, RegisterWord,
};
use cellgov_time::Budget;
use cellgov_trace::HostWriter;

use super::batch_settle_tests::{
    bytes_in, commit_writes, record_windows, refuse_both, S1, SEG_SIZE, W1, W2, WORD,
};
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::state::Runtime;
use crate::runtime::{StepError, UnsettledHostWrite};

/// The span of the register file of the owner.
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
/// The one word of that file, which names the owned bytes.
const OWNER: u64 = SPAN.0 + 0x10;
/// The 4 bytes at the word's value that the device owns.
const OWNED: u64 = 0x6000;

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 4)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// Declares in `mem` a register file whose owner owns [`OWNED`].
fn own_bytes(mem: &mut GuestMemory) {
    mem.declare_unmodelled(SPAN.0, SPAN.1)
        .expect("a span outside every region");
    mem.declare_registers(&[(OWNER, RegisterWord::known(OWNED as u32))], refuse)
        .expect("an aligned word of the span");
    mem.declare_register_owner(OWNER, at_word)
        .expect("the word is declared");
}

#[test]
fn a_sibling_over_bytes_a_device_owns_stops_the_run_and_lands_no_write() {
    let view = 0x5000;
    let cases = [
        ("a sibling in another space", S1),
        ("a sibling in the source space", AddressSpaceId::BOOT),
    ];
    for (name, space) in cases {
        let mut boot = GuestMemory::new(0x100);
        if space == AddressSpaceId::BOOT {
            own_bytes(&mut boot);
        }
        let mut rt = Runtime::new(boot, Budget::new(100), 100);
        if space == S1 {
            let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
            own_bytes(&mut child);
            rt.create_address_space_with(S1, child)
                .expect("a fresh space id");
        }
        rt.register_shared_mapping(1, SEG_SIZE, &[(AddressSpaceId::BOOT, view), (space, OWNED)])
            .expect("two views of one fresh key");

        commit_writes(&mut rt, vec![view]).expect("the batch commits nothing");

        // The memory refuses a read of the owned bytes, so only the source
        // shows that the batch landed no write.
        assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view), [0; 4], "{name}");
        assert_eq!(
            rt.unsettled_host_write(),
            Some(UnsettledHostWrite {
                writer: HostWriter::SharedViewFanout,
                space,
                addr: OWNED,
                register_file: OWNER,
                owners: 1,
            }),
            "{name}"
        );
        assert_eq!(
            rt.step().err(),
            Some(StepError::HostWriteUnsettled),
            "{name}"
        );
    }
}

#[test]
fn two_siblings_in_one_space_that_no_file_settles_together_stop_at_the_first_of_them() {
    let mut rt = Runtime::new(GuestMemory::new(0x100), Budget::new(100), 100);
    let mut child = GuestMemory::from_regions(Vec::new()).expect("an empty region set");
    record_windows(&mut child, &[W1, W2], refuse_both);
    rt.create_address_space_with(S1, child)
        .expect("a fresh space id");
    let (view, first, second) = (0x5000, W1.real + 0x100, W2.real + 0x100);
    rt.register_shared_mapping(
        1,
        SEG_SIZE,
        &[(AddressSpaceId::BOOT, view), (S1, first), (S1, second)],
    )
    .expect("three views of one fresh key");

    commit_writes(&mut rt, vec![view]).expect("the batch commits nothing");

    assert_eq!(bytes_in(&rt, AddressSpaceId::BOOT, view), [0; 4]);
    assert_eq!(bytes_in(&rt, S1, first), [0; 4]);
    assert_eq!(bytes_in(&rt, S1, second), [0; 4]);
    assert_eq!(
        rt.unsettled_host_write(),
        Some(UnsettledHostWrite {
            writer: HostWriter::SharedViewFanout,
            space: S1,
            addr: first,
            register_file: WORD,
            owners: 1,
        })
    );
    assert_eq!(rt.step().err(), Some(StepError::HostWriteUnsettled));
}
