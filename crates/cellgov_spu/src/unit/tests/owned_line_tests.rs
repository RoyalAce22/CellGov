//! A getllar, putllc or putlluc on a line that holds a device-owned byte
//! stops at that byte before it changes the reservation, the atomic status
//! or local store. A putllc that stores nothing, and an atomic command on
//! the line beside the owned bytes, run as usual.

use crate::exec::SpuFault;
use crate::fault_codes::{
    describe_guest_fault, guest_fault_for, FAULT_DETAIL_MASK, FAULT_DEVICE_OWNED_LINE,
    FAULT_REFUSED_MFC_CMD,
};
use crate::SpuExecutionUnit;
use cellgov_effects::{Effect, FaultKind};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, YieldReason};
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, PageSize, RegisterStore, RegisterWord,
};
use cellgov_ps3_abi::hw::ppu::CELL_EA_LIMIT;
use cellgov_ps3_abi::hw::spu::{
    MFC_ATOMIC_STAT_S, MFC_CMD, MFC_GET, MFC_GETLLAR, MFC_LSA, MFC_PUTLLC, MFC_PUTLLUC,
    MFC_SPU_QUEUE_DEPTH,
};
use cellgov_sync::{ReservationTable, ReservedLine, RESERVATION_LINE_BYTES};
use cellgov_time::Budget;

use crate::test_asm::{il, wrch};

const UNIT: u64 = 7;
const MEM_BYTES: usize = 0x2000;
/// A second region past the one `GuestMemory::new` installs.
const AUX_BASE: u64 = 0x10000;
const AUX_LEN: usize = 0x1000;
/// The line the commands name, and an address inside it.
const LINE_EA: u64 = AUX_BASE + 0x80;
const INSIDE_EA: u64 = LINE_EA + 0x10;
const OWNED: u64 = LINE_EA + 0x40;
const OWNED_LEN: u64 = 8;
const SPAN: u64 = 0x4_0000;
const LSA: u32 = 0x200;
const LINE: usize = RESERVATION_LINE_BYTES as usize;
const TOP_LINE: u64 = CELL_EA_LIMIT + 1 - RESERVATION_LINE_BYTES;

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The 8 bytes at the value of the file's one word.
fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), OWNED_LEN)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// The 0x100 bytes from the middle of the top line to past the end of the
/// address space.
fn at_top(_: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(TOP_LINE + 0x40), 0x100)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

fn memory_owning_top() -> GuestMemory {
    let mut mem = GuestMemory::new(MEM_BYTES);
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    mem.declare_registers(&[(SPAN, RegisterWord::known(0))], refuse)
        .unwrap();
    mem.declare_register_owner(SPAN, at_top).unwrap();
    mem
}

/// Guest memory with the auxiliary region, whose line at [`LINE_EA`]
/// holds the byte values 1 to 128, and a device that owns the 8 bytes
/// from `owned`.
fn memory_owning(owned: u64) -> GuestMemory {
    let mut mem = GuestMemory::new(MEM_BYTES);
    mem.install_region(AUX_BASE, AUX_LEN, "aux", PageSize::Page64K)
        .unwrap();
    let line: [u8; LINE] = std::array::from_fn(|i| i as u8 + 1);
    let range = ByteRange::new(GuestAddr::new(LINE_EA), RESERVATION_LINE_BYTES).unwrap();
    mem.apply_commit(range, &line).unwrap();
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    mem.declare_registers(&[(SPAN, RegisterWord::known(owned as u32))], refuse)
        .unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    mem
}

/// A unit whose local store holds `il $10, cmd; wrch $ch21, $10` and
/// whose MFC channels name [`INSIDE_EA`].
fn unit_issuing(cmd: u32) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    let s = unit.state_mut();
    s.channels.mfc_lsa = LSA;
    s.channels.mfc_eah = 0;
    s.channels.mfc_eal = INSIDE_EA as u32;
    s.channels.mfc_size = RESERVATION_LINE_BYTES as u32;
    s.channels.mfc_tag_id = 0;
    s.ls[0..4].copy_from_slice(&il(10, cmd).to_be_bytes());
    s.ls[4..8].copy_from_slice(&wrch(MFC_CMD, 10).to_be_bytes());
    unit
}

fn run(unit: &mut SpuExecutionUnit, mem: &GuestMemory) -> (ExecutionStepResult, Vec<Effect>) {
    let mut effects = Vec::new();
    let r = unit.run_until_yield(Budget::new(100), &ExecutionContext::new(mem), &mut effects);
    (r, effects)
}

fn stop(r: &ExecutionStepResult) -> (Option<FaultKind>, Option<u64>, Option<u64>, Option<u64>) {
    let d = &r.local_diagnostics;
    (r.fault, d.faulting_ea, d.faulting_ra, d.pc)
}

/// The stop at [`OWNED`] of the `wrch` at pc 4.
fn owned_stop() -> (Option<FaultKind>, Option<u64>, Option<u64>, Option<u64>) {
    let code = FAULT_DEVICE_OWNED_LINE | (OWNED as u32 & 0xFFFF);
    (
        Some(FaultKind::Guest(code)),
        Some(OWNED),
        Some(OWNED),
        Some(4),
    )
}

fn stores_or_refusals(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| {
            matches!(
                e,
                Effect::SharedWriteIntent { .. }
                    | Effect::ConditionalStore { .. }
                    | Effect::MfcInvalidCommand { .. }
                    | Effect::ReservationAcquire { .. }
            )
        })
        .count()
}

#[test]
fn a_getllar_on_a_line_with_an_owned_byte_stops_there() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_GETLLAR);
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(r.yield_reason, YieldReason::Fault);
    assert_eq!(stop(&r), owned_stop());
    assert_eq!(stores_or_refusals(&effects), 0);
    let s = unit.state();
    assert_eq!(s.reservation(), None);
    assert!(!s.channels.atomic_status_ready);
    assert_eq!(s.ls[LSA as usize..LSA as usize + LINE], [0u8; LINE]);
}

#[test]
fn a_putllc_that_holds_the_line_stops_at_its_owned_byte_and_keeps_the_reservation() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_PUTLLC);
    let held = Some(ReservedLine::containing(LINE_EA));
    unit.state_mut().set_reservation(held);
    let mut table = ReservationTable::new();
    table.insert_or_replace(UnitId::new(UNIT), ReservedLine::containing(LINE_EA));
    let ctx = ExecutionContext::new(&mem).with_reservations(&table);
    let mut effects = Vec::new();
    let r = unit.run_until_yield(Budget::new(100), &ctx, &mut effects);
    assert_eq!(stop(&r), owned_stop());
    assert_eq!(stores_or_refusals(&effects), 0);
    assert_eq!(unit.state().reservation(), held);
    assert!(!unit.state().channels.atomic_status_ready);
}

#[test]
fn a_putlluc_on_a_line_with_an_owned_byte_stops_there() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_PUTLLUC);
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(stop(&r), owned_stop());
    assert_eq!(stores_or_refusals(&effects), 0);
    assert!(!unit.state().channels.atomic_status_ready);
}

#[test]
fn a_command_behind_an_area_stops_by_name_before_the_line_at_its_address_is_read() {
    // The address is an effective address that nothing translated, so the
    // owner of the same real address says nothing about the command.
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_GETLLAR);
    let program = unit.state().ls[..16].to_vec();
    unit.enter_spu_area();
    unit.land_local_store(0, &program).unwrap();
    let (r, effects) = run(&mut unit, &mem);
    let code = FAULT_REFUSED_MFC_CMD | MFC_GETLLAR;
    assert_eq!(
        stop(&r),
        (Some(FaultKind::Guest(code)), Some(INSIDE_EA), None, Some(4))
    );
    assert_eq!(effects, []);
    let channels = &unit.state().channels;
    assert_eq!(channels.cmd_queue_free, MFC_SPU_QUEUE_DEPTH);
    assert_eq!(u64::from(channels.mfc_eal), INSIDE_EA);
}

#[test]
fn a_putllc_with_no_reservation_fails_without_a_stop() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_PUTLLC);
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
    assert_eq!(stores_or_refusals(&effects), 0);
    assert_eq!(unit.state().channels.atomic_status, MFC_ATOMIC_STAT_S);
}

#[test]
fn a_getllar_on_the_line_before_the_owned_bytes_reads_it() {
    let mem = memory_owning(LINE_EA + RESERVATION_LINE_BYTES);
    let mut unit = unit_issuing(MFC_GETLLAR);
    let (r, _) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
    let line: [u8; LINE] = std::array::from_fn(|i| i as u8 + 1);
    assert_eq!(unit.state().ls[LSA as usize..LSA as usize + LINE], line);
    assert_eq!(
        unit.state().reservation(),
        Some(ReservedLine::containing(LINE_EA))
    );
}

#[test]
fn a_putllc_whose_reservation_names_another_line_fails_without_a_stop() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_PUTLLC);
    let other = ReservedLine::containing(LINE_EA + RESERVATION_LINE_BYTES);
    unit.state_mut().set_reservation(Some(other));
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
    assert_eq!(stores_or_refusals(&effects), 0);
    assert_eq!(unit.state().channels.atomic_status, MFC_ATOMIC_STAT_S);
}

#[test]
fn a_get_on_a_line_with_an_owned_byte_is_not_stopped() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_GET);
    let (r, _) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
}

#[test]
fn a_getllar_that_stalls_on_a_full_queue_is_not_stopped() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_GETLLAR);
    let ctx = ExecutionContext::new(&mem).with_dma_queue_occupancy(MFC_SPU_QUEUE_DEPTH);
    let mut effects = Vec::new();
    let r = unit.run_until_yield(Budget::new(100), &ctx, &mut effects);
    assert_eq!(r.fault, None);
    assert_eq!(r.yield_reason, YieldReason::ChannelStall);
    assert_eq!(stores_or_refusals(&effects), 0);
}

#[test]
fn an_atomic_command_word_written_to_another_channel_is_not_stopped() {
    let mem = memory_owning(OWNED);
    let mut unit = unit_issuing(MFC_GETLLAR);
    let s = unit.state_mut();
    s.ls[4..8].copy_from_slice(&wrch(MFC_LSA, 10).to_be_bytes());
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
    assert_eq!(stores_or_refusals(&effects), 0);
    assert_eq!(unit.state().reservation(), None);
}

#[test]
fn a_getllar_on_the_top_line_stops_at_its_owned_byte_above_4_gib() {
    let mem = memory_owning_top();
    let mut unit = unit_issuing(MFC_GETLLAR);
    let s = unit.state_mut();
    s.channels.mfc_eah = (TOP_LINE >> 32) as u32;
    s.channels.mfc_eal = (TOP_LINE + 0x10) as u32;
    let (r, _) = run(&mut unit, &mem);
    let owned = TOP_LINE + 0x40;
    let code = FAULT_DEVICE_OWNED_LINE | (owned as u32 & 0xFFFF);
    assert_eq!(r.fault, Some(FaultKind::Guest(code)));
    assert_eq!(r.local_diagnostics.faulting_ea, Some(owned));
    assert_eq!(r.local_diagnostics.faulting_ra, Some(owned));
}

#[test]
fn a_getllar_past_the_end_of_the_address_space_is_refused_not_stopped() {
    let mem = memory_owning_top();
    let mut unit = unit_issuing(MFC_GETLLAR);
    let s = unit.state_mut();
    s.channels.mfc_eah = ((CELL_EA_LIMIT + 1) >> 32) as u32;
    s.channels.mfc_eal = 0x10;
    let (r, effects) = run(&mut unit, &mem);
    assert_eq!(r.fault, None);
    assert!(matches!(
        effects.as_slice(),
        [Effect::MfcInvalidCommand { .. }]
    ));
}

#[test]
fn the_owned_line_code_names_its_class_and_the_address_low_half() {
    let code = FAULT_DEVICE_OWNED_LINE | 0x00C0;
    assert_eq!(FAULT_DEVICE_OWNED_LINE, 0x000D_0000);
    assert_eq!(
        describe_guest_fault(code).as_deref(),
        Some("SPU_DEVICE_OWNED_LINE (detail=0x00c0)")
    );
}

#[test]
fn an_owned_byte_address_with_every_bit_set_keeps_its_class() {
    // The guest picks the line's address, so every bit of the field can be
    // set. The detail keeps only the low half, and the class stays the same.
    let code = match guest_fault_for(SpuFault::DeviceOwnedLine(u64::MAX)) {
        FaultKind::Guest(code) => code,
        other => panic!("expected a guest fault, got {other:?}"),
    };
    assert_eq!(code & !FAULT_DETAIL_MASK, FAULT_DEVICE_OWNED_LINE);
    assert_eq!(code & FAULT_DETAIL_MASK, 0xFFFF);
}
