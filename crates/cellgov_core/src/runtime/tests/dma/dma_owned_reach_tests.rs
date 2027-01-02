//! A transfer that reads or writes a byte a device owns is held when the
//! queue reaches it, with the stop that names the owner's register file.

use cellgov_dma::{DmaCompletion, DmaDirection, DmaRequest, TransferReach};
use cellgov_event::UnitId;
use cellgov_lv2::ThreadGroupTable;
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, PageSize, Region, RegisterStore,
    RegisterWord,
};
use cellgov_time::{Budget, GuestTicks};
use cellgov_trace::HostWriter;

use super::{reach_transfer, Runtime};
use crate::runtime::spaces::{AddressSpaceId, SpaceTable};
use crate::runtime::UnsettledHostWrite;

const ISSUER: UnitId = UnitId::new(1);
const SPAN: (u64, u64) = (0x240_0381_0000, 0x1_0000);
const WORD: u64 = SPAN.0 + 0x10;
const OWNED: u64 = 0x1080;

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), 8)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

fn owning() -> GuestMemory {
    let mut mem = GuestMemory::from_regions(vec![Region::new(0, 0x4000, "main", PageSize::Page4K)])
        .expect("one region");
    mem.declare_unmodelled(SPAN.0, SPAN.1).expect("a span");
    mem.declare_registers(&[(WORD, RegisterWord::known(OWNED as u32))], refuse)
        .expect("a word of the span");
    mem.declare_register_owner(WORD, at_word)
        .expect("the word is declared");
    mem
}

/// An 8-byte transfer between main storage at `ea` and local store 0x100.
fn transfer(direction: DmaDirection, ea: u64) -> DmaCompletion {
    let main = ByteRange::new(GuestAddr::new(ea), 8).expect("range");
    let local = ByteRange::new(GuestAddr::new(0x100), 8).expect("range");
    let (src, dst) = match direction {
        DmaDirection::Put => (local, main),
        DmaDirection::Get => (main, local),
    };
    let request = DmaRequest::new(direction, src, dst, ISSUER).expect("matching sizes");
    DmaCompletion::new(request, GuestTicks::ZERO)
}

/// An 8-byte put from `source` to main storage at 0x100, with no local
/// store behind its source.
fn main_put(source: u64) -> DmaRequest {
    let from = ByteRange::new(GuestAddr::new(source), 8).expect("range");
    let to = ByteRange::new(GuestAddr::new(0x100), 8).expect("range");
    DmaRequest::new(DmaDirection::Put, from, to, ISSUER).expect("matching sizes")
}

fn runtime() -> Runtime {
    Runtime::new(owning(), Budget::new(100), 100)
}

fn held_at(addr: u64) -> Option<UnsettledHostWrite> {
    Some(UnsettledHostWrite {
        writer: HostWriter::DmaCompletion,
        space: AddressSpaceId::BOOT,
        addr,
        register_file: WORD,
        owners: 1,
    })
}

#[test]
fn a_get_or_put_that_reaches_an_owned_byte_is_held_with_the_stop() {
    let (memory, spaces, groups) = (owning(), SpaceTable::default(), ThreadGroupTable::new());
    for (direction, ea) in [
        (DmaDirection::Get, OWNED - 4),
        (DmaDirection::Put, OWNED + 4),
    ] {
        let c = transfer(direction, ea);
        let mut held = None;
        let reached = reach_transfer(&memory, &spaces, &groups, &c, true, &mut held);
        assert_eq!(reached, TransferReach::Hold, "{direction:?}");
        assert_eq!(held, held_at(ea), "{direction:?}");
    }
}

#[test]
fn a_get_of_no_bytes_inside_the_owned_bytes_completes() {
    let (memory, spaces, groups) = (owning(), SpaceTable::default(), ThreadGroupTable::new());
    let main = ByteRange::new(GuestAddr::new(OWNED + 4), 0).expect("range");
    let local = ByteRange::new(GuestAddr::new(0x100), 0).expect("range");
    let request = DmaRequest::new(DmaDirection::Get, main, local, ISSUER).expect("matching sizes");
    let c = DmaCompletion::new(request, GuestTicks::ZERO);
    let mut held = None;
    let reached = reach_transfer(&memory, &spaces, &groups, &c, false, &mut held);
    assert_eq!(reached, TransferReach::Complete);
    assert_eq!(held, None);
}

#[test]
fn a_transfer_beside_the_owned_bytes_completes() {
    let (memory, spaces, groups) = (owning(), SpaceTable::default(), ThreadGroupTable::new());
    for direction in [DmaDirection::Get, DmaDirection::Put] {
        for ea in [OWNED - 8, OWNED + 8] {
            let c = transfer(direction, ea);
            let mut held = None;
            let reached = reach_transfer(&memory, &spaces, &groups, &c, true, &mut held);
            assert_eq!(reached, TransferReach::Complete, "{direction:?} at {ea:#x}");
            assert_eq!(held, None, "{direction:?} at {ea:#x}");
        }
    }
}

#[test]
fn a_put_reads_owned_main_storage_only_when_neither_a_payload_nor_local_store_holds_its_bytes() {
    let (memory, spaces, groups) = (owning(), SpaceTable::default(), ThreadGroupTable::new());
    let in_main = DmaCompletion::new(main_put(OWNED + 4), GuestTicks::ZERO);
    let in_local = DmaCompletion::new(
        main_put(OWNED + 4).with_local_store_source(),
        GuestTicks::ZERO,
    );
    let mut held = None;
    let reached = reach_transfer(&memory, &spaces, &groups, &in_main, false, &mut held);
    assert_eq!(reached, TransferReach::Hold);
    assert_eq!(held, held_at(OWNED + 4));
    for (c, payloaded) in [(&in_main, true), (&in_local, false)] {
        let mut held = None;
        let reached = reach_transfer(&memory, &spaces, &groups, c, payloaded, &mut held);
        assert_eq!(reached, TransferReach::Complete, "payloaded {payloaded}");
        assert_eq!(held, None, "payloaded {payloaded}");
    }
}

#[test]
fn a_completed_get_of_owned_bytes_keeps_the_stop_and_logs_no_break() {
    let site = "runtime.dma_source_unread";
    let mut rt = runtime();
    rt.land_get(&transfer(DmaDirection::Get, OWNED - 4));
    assert_eq!(rt.unsettled_host_write(), held_at(OWNED - 4));
    assert_eq!(rt.lv2_host().invariant_break_site_count(site), 0);
}

#[test]
fn a_completed_get_of_unmapped_bytes_logs_its_break_and_keeps_no_stop() {
    let site = "runtime.dma_source_unread";
    let mut rt = runtime();
    rt.land_get(&transfer(DmaDirection::Get, 0x8000));
    assert_eq!(rt.unsettled_host_write(), None);
    assert_eq!(rt.lv2_host().invariant_break_site_count(site), 1);
}

#[test]
fn a_completed_put_from_owned_main_storage_keeps_the_stop_and_lands_nothing() {
    let site = "runtime.dma_source_unread";
    let mut rt = runtime();
    let c = DmaCompletion::new(main_put(OWNED + 4), GuestTicks::ZERO);
    rt.apply_dma_transfer(&c, None);
    assert_eq!(rt.unsettled_host_write(), held_at(OWNED + 4));
    assert_eq!(rt.lv2_host().invariant_break_site_count(site), 0);
    let landed = ByteRange::new(GuestAddr::new(0x100), 8).expect("range");
    assert_eq!(rt.memory.read(landed).expect("mapped").to_vec(), [0; 8]);
}
