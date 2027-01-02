//! A completed transfer whose main-storage source starts at a byte that
//! two register files own stops naming the lower file and counting both.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest};
use cellgov_event::UnitId;
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use super::Runtime;
use crate::runtime::spaces::AddressSpaceId;
use crate::runtime::UnsettledHostWrite;

const ISSUER: UnitId = UnitId::new(1);
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
/// The lower file, which owns `[0x1080, 0x1088)`.
const WORD_A: u64 = SPAN.0 + 0x10;
/// The higher file, which owns `[0x1084, 0x108C)`.
const WORD_B: u64 = SPAN.0 + 0x100;
/// The first byte that both files own.
const SHARED: u64 = 0x1084;

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

fn owning_twice() -> Runtime {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.declare_unmodelled(SPAN.0, SPAN.1).expect("a span");
    for (word, at) in [(WORD_A, 0x1080_u32), (WORD_B, SHARED as u32)] {
        mem.declare_registers(&[(word, RegisterWord::known(at))], refuse)
            .expect("a word of the span");
        mem.declare_register_owner(word, at_word)
            .expect("the word is declared");
    }
    Runtime::new(mem, Budget::new(100), 100)
}

fn range(addr: u64) -> ByteRange {
    ByteRange::new(GuestAddr::new(addr), 8).expect("range")
}

fn stop_at_shared() -> Option<UnsettledHostWrite> {
    Some(UnsettledHostWrite {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        addr: SHARED,
        register_file: WORD_A,
        owners: 2,
    })
}

#[test]
fn a_completed_get_from_a_shared_byte_counts_both_owners() {
    let mut rt = owning_twice();
    let request = DmaRequest::new(DmaDirection::Get, range(SHARED), range(0x100), ISSUER)
        .expect("matching sizes");
    rt.land_get(&DmaCompletion::new(request, GuestTicks::ZERO));
    assert_eq!(rt.unsettled_host_write(), stop_at_shared());
}

#[test]
fn a_completed_put_from_a_shared_main_storage_byte_counts_both_owners() {
    let mut rt = owning_twice();
    let request = DmaRequest::new(DmaDirection::Put, range(SHARED), range(0x100), ISSUER)
        .expect("matching sizes");
    rt.apply_dma_transfer(&DmaCompletion::new(request, GuestTicks::ZERO), None);
    assert_eq!(rt.unsettled_host_write(), stop_at_shared());
}
