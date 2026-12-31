//! What an MFC command of an SPU behind an area leaves in the SPU, after
//! CellGov ran it and after CellGov refused it.

use cellgov_dma::MfcCommandError;
use cellgov_event::UnitId;
use cellgov_exec::{AreaMainStorage, MfcRefusal, RefusedMfcCommand, YieldReason};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::*;
use cellgov_sync::ReservedLine;

use super::super::command::execute_mfc_cmd;
use super::super::list::acknowledge_list_stall;
use super::*;

const UNIT: UnitId = UnitId::new(4);

/// The page of the effective addresses that translate, and its real
/// address.
const PAGE_EA: u64 = 0x5_0000_3000;
const PAGE_REAL: u64 = 0x1_0000_7000;

/// A caching-inhibited page at the same real address.
const INHIBITED_EA: u64 = PAGE_EA + 0x1000;

/// Another page at the same real address. A real address has 42 bits, and an
/// effective address has 64 [CBE-Handbook p:79 s:4.2.1].
const HIGH_EA: u64 = 0x8000_0400_0000_3000;

/// The line that the local store of [`state`] holds.
const LINE: u32 = 0x400;
const LIST: u32 = 0x800;

/// The byte of the page table entry that an access changes.
fn entry_byte(access: MfcAccess) -> (ByteRange, u8) {
    let at = if access == MfcAccess::Get { 6 } else { 7 };
    let byte = ByteRange::new(GuestAddr::new(0x9000 + at), 1).unwrap();
    (byte, 0x80)
}

/// An MFC that translates the addresses of the pages above.
#[derive(Debug)]
struct Pages;

impl AreaMfc for Pages {
    fn queues_run(&self) -> bool {
        true
    }

    fn main_storage_pages(
        &self,
        ea: u64,
        len: u64,
        access: MfcAccess,
    ) -> Result<Vec<AreaMainStorage>, MfcRefusal> {
        let page = ea & !0xFFF;
        if ![PAGE_EA, INHIBITED_EA, HIGH_EA].contains(&page) {
            return Err(MfcRefusal::Unmodelled("no page"));
        }
        let real = PAGE_REAL | (ea & 0xFFF);
        Ok(vec![AreaMainStorage {
            range: ByteRange::new(GuestAddr::new(real), len).unwrap(),
            caching_inhibited: page == INHIBITED_EA,
            entry_writes: vec![entry_byte(access)],
        }])
    }

    fn queued_byte(&self, _put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal> {
        Err(MfcRefusal::UnwrittenLocalStore(lsa))
    }
}

impl MainStorage for Pages {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        true
    }

    fn read_only(&self, _base: u64, _len: u64) -> bool {
        true
    }

    fn mfc_unmapped(&self, _base: u64, _len: u64) -> bool {
        true
    }

    fn area_mfc(&self) -> Option<&dyn AreaMfc> {
        Some(self)
    }
}

/// An SPU behind an area with the parameters of a 128-byte command at
/// `offset` of the page, and a reservation on the line at the real address
/// `reserved`.
fn state(offset: u32, reserved: u64) -> SpuState {
    let mut state = SpuState::new();
    state.enter_area();
    state.write_ls_wrapped(LINE, &[7; 128]);
    state.set_reservation(Some(ReservedLine::containing(reserved)));
    let channels = &mut state.channels;
    channels.cmd_queue_free = MFC_SPU_QUEUE_DEPTH;
    channels.mfc_lsa = LINE;
    channels.mfc_eah = (PAGE_EA >> 32) as u32;
    channels.mfc_eal = PAGE_EA as u32 | offset;
    channels.mfc_size = 128;
    state
}

#[test]
fn a_lock_line_command_reserves_and_stores_the_real_line_and_records_the_address_of_its_line() {
    // The reserved real line, the command, the real line that it moves, the
    // status that it leaves and the access that it translates for. A
    // putllc without the reservation stores nothing and gives S
    // [CBEA p:131 s:9.4]. The unit sets the status of a getllar after the
    // line arrives.
    let line = Some(PAGE_REAL + 0x80);
    let (get, put) = (MfcAccess::Get, MfcAccess::Put);
    let rows = [
        (PAGE_REAL, MFC_GETLLAR, line, 0, get),
        (PAGE_REAL + 0x80, MFC_PUTLLC, line, 0, put),
        (PAGE_REAL, MFC_PUTLLC, None, MFC_ATOMIC_STAT_S, put),
        // The effective address is no real address.
        (PAGE_EA + 0x80, MFC_PUTLLC, None, MFC_ATOMIC_STAT_S, put),
        (PAGE_REAL, MFC_PUTLLUC, line, MFC_ATOMIC_STAT_U, put),
    ];
    let pages = [PAGE_EA, HIGH_EA];
    let cases = pages.iter().flat_map(|&page| rows.map(|row| (page, row)));
    for (page, (reserved, command, moved, status, access)) in cases {
        let mut state = state(0x84, reserved);
        state.channels.mfc_eah = (page >> 32) as u32;
        // An unaligned MFC_LSA names the line that contains it, as in the
        // `spu_atomic_misaligned_lsa` console capture.
        state.channels.mfc_lsa = LINE + 0x10;
        let before = state.channels.clone();
        let outcome = execute_mfc_cmd(command, &mut state, UNIT, &Pages);
        let store = outcome.effects().iter().find_map(|effect| match effect {
            Effect::ConditionalStore { range, .. } | Effect::SharedWriteIntent { range, .. } => {
                Some(range.start().raw())
            }
            _ => None,
        });
        let read = match outcome {
            SpuStepOutcome::MemoryRead {
                ea, acquire_line, ..
            } => acquire_line.filter(|&acquired| acquired == ea),
            _ => None,
        };
        assert_eq!(
            store.or(read),
            moved,
            "{page:#x} {command:#x} {reserved:#x}"
        );
        assert_eq!(state.channels.atomic_status, status, "{command:#x}");
        assert_eq!(
            (state.channels.mfc_eah, state.channels.mfc_eal),
            (before.mfc_eah, before.mfc_eal),
            "{command:#x}"
        );
        assert_eq!(state.take_mfc_address(), Some(page + 0x80));
        assert_eq!(state.take_entry_writes(), [entry_byte(access)]);
    }
}

/// Stores each `(size, ea)` pair as a list element at [`LIST`], and gives the
/// channels that list.
fn write_list(state: &mut SpuState, elements: &[(u32, u32)]) {
    for (at, (size, ea)) in (LIST..).step_by(8).zip(elements) {
        state.write_ls_wrapped(at, &size.to_be_bytes());
        state.write_ls_wrapped(at + 4, &ea.to_be_bytes());
    }
    state.channels.mfc_eal = LIST;
    state.channels.mfc_size = 8 * elements.len() as u32;
}

#[test]
fn a_command_that_moves_no_byte_translates_no_address() {
    let page = u64::from(PAGE_EA as u32);
    let rows = [
        (MFC_PUT, 0, page + 0x10),
        (MFC_PUTL, 0, page + 0x10),
        (MFC_GET, 0, page + 0x10),
        (MFC_GETL, 0, page + 0x10),
        (MFC_BARRIER, 128, 0),
        // The CBE runs a touch as a nop [CBE-Handbook p:151 s:6.2.2.4].
        (MFC_SDCRT, 128, 0),
        // Less than one block of 128 bytes.
        (MFC_SDCRZ, 64, page),
    ];
    for (command, size, named) in rows {
        let mut state = state(0x10, 0);
        // No page translates this address.
        state.channels.mfc_eah = 0;
        state.channels.mfc_lsa |= 0x10;
        state.channels.mfc_size = size;
        if matches!(command, MFC_PUTL | MFC_GETL) {
            write_list(&mut state, &[(size, PAGE_EA as u32 | 0x10)]);
        }
        let outcome = execute_mfc_cmd(command, &mut state, UNIT, &Pages);
        let [Effect::DmaEnqueue { request, .. }] = outcome.effects() else {
            panic!("{command:#x} {outcome:?}");
        };
        let main = request.main_storage_write().unwrap_or(request.source());
        assert_eq!(main.start().raw(), named, "{command:#x}");
        assert_eq!(state.take_mfc_address(), None, "{command:#x}");
    }
}

#[test]
fn a_list_translates_the_elements_after_a_stall_when_the_program_acknowledges_it() {
    let real = |outcome: &SpuStepOutcome| -> Vec<u64> {
        let mut starts = Vec::new();
        for effect in outcome.effects() {
            if let Effect::DmaEnqueue { request, .. } = effect {
                starts.push(request.source().start().raw());
            }
        }
        starts
    };
    let page = PAGE_EA as u32;
    let stall = MFC_LIST_STALL_NOTIFY | 16;
    let mut state = state(0, 0);
    write_list(
        &mut state,
        &[(stall, page), (16, page + 16), (16, page + 0x6000)],
    );
    let outcome = execute_mfc_cmd(MFC_GETL, &mut state, UNIT, &Pages);
    assert_eq!(real(&outcome), [PAGE_REAL]);
    assert_eq!(state.take_mfc_address(), Some(PAGE_EA));
    state.channels.lists[0].stalled = true;

    // The last element names no page, so the acknowledgment has no effect.
    let before = state.channels.clone();
    let outcome = acknowledge_list_stall(0, &mut state, UNIT, &Pages);
    let refusal = RefusedMfcCommand {
        word: MFC_GETL,
        ea: PAGE_EA + 0x6000,
        refusal: MfcRefusal::Unmodelled("no page"),
    };
    let expected = SpuStepOutcome::Fault(SpuFault::RefusedMfcCommand(refusal));
    assert_eq!(outcome, expected);
    assert_eq!(state.channels, before);

    // The last element moves three lines.
    write_list(&mut state, &[(stall, page), (16, page + 16), (0x110, page)]);
    let outcome = acknowledge_list_stall(0, &mut state, UNIT, &Pages);
    assert_eq!(real(&outcome), [PAGE_REAL + 16, PAGE_REAL]);
    assert_eq!(state.take_mfc_address(), Some(PAGE_EA + 0x100));
}

#[test]
fn a_refused_command_leaves_the_channels_and_the_reservation() {
    use MfcRefusal::{Invalid, UnwrittenLocalStore};
    let unwritten = 0x2000;
    type Setup = fn(&mut SpuState);
    let inhibited =
        "an atomic access to a caching-inhibited page raises the MFC data storage interrupt";
    let rows: [(u32, Setup, u64, MfcRefusal); 14] = [
        (
            MFC_GETLLAR,
            |state| state.channels.mfc_eal = INHIBITED_EA as u32 | 0x84,
            INHIBITED_EA + 0x80,
            MfcRefusal::Unmodelled(inhibited),
        ),
        (
            // The first address above every real address, with no page.
            MFC_GETLLAR,
            |state| (state.channels.mfc_eah, state.channels.mfc_eal) = (0x400, 0),
            0x400_0000_0000,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            // The last line of the effective address space ends at 2^64.
            MFC_GETLLAR,
            |state| (state.channels.mfc_eah, state.channels.mfc_eal) = (u32::MAX, u32::MAX),
            0xFFFF_FFFF_FFFF_FF80,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            MFC_GET,
            |state| {
                let last = (u32::MAX, 0xFFFF_FFF0);
                (state.channels.mfc_eah, state.channels.mfc_eal) = last;
                state.channels.mfc_size = 16;
            },
            0xFFFF_FFFF_FFFF_FFF0,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            // The transfer runs past 2^64, and its first address has no page.
            MFC_PUT,
            |state| {
                let last = (u32::MAX, 0xFFFF_FFF0);
                (state.channels.mfc_eah, state.channels.mfc_eal) = last;
            },
            0xFFFF_FFFF_FFFF_FFF0,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            MFC_SDCRZ,
            |state| (state.channels.mfc_eah, state.channels.mfc_eal) = (u32::MAX, 0xFFFF_FF80),
            0xFFFF_FFFF_FFFF_FF80,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            MFC_GETL,
            |state| {
                write_list(state, &[(16, 0xFFFF_FFF0)]);
                state.channels.mfc_eah = u32::MAX;
            },
            0xFFFF_FFFF_FFFF_FFF0,
            MfcRefusal::Unmodelled("no page"),
        ),
        (
            MFC_PUTLLC,
            |state| state.channels.mfc_lsa = 0x2000,
            PAGE_EA,
            UnwrittenLocalStore(unwritten),
        ),
        (
            // The queued form checks its line when it queues.
            MFC_PUTQLLUC,
            |state| state.channels.mfc_lsa = 0x2000,
            PAGE_EA,
            UnwrittenLocalStore(unwritten),
        ),
        (
            MFC_PUTQLLUC,
            |state| state.channels.mfc_tag_id = 32,
            PAGE_EA,
            Invalid(MfcCommandError::ReservedTagBits(32)),
        ),
        (
            MFC_GET,
            |state| state.channels.mfc_size = 24,
            PAGE_EA,
            Invalid(MfcCommandError::SizeUnaligned(24)),
        ),
        (
            // Only the proxy queue takes the command.
            0x48,
            |_| {},
            PAGE_EA,
            Invalid(MfcCommandError::ProxyOnlyCommand(0x48)),
        ),
        (
            // The first element is good.
            MFC_PUTL,
            |state| write_list(state, &[(16, PAGE_EA as u32), (24, PAGE_EA as u32)]),
            PAGE_EA,
            Invalid(MfcCommandError::SizeUnaligned(24)),
        ),
        (
            // Nothing wrote the second element, so its address is unknown.
            MFC_PUTL,
            |state| {
                write_list(state, &[(16, PAGE_EA as u32)]);
                state.channels.mfc_size = 16;
            },
            PAGE_EA & !0xFFFF_FFFF,
            UnwrittenLocalStore(LIST + 8),
        ),
    ];
    for (word, setup, ea, refusal) in rows {
        let mut state = state(0, PAGE_REAL);
        setup(&mut state);
        let before = (state.channels.clone(), state.reservation());
        let outcome = execute_mfc_cmd(word, &mut state, UNIT, &Pages);
        let command = RefusedMfcCommand { word, ea, refusal };
        let expected = SpuStepOutcome::Fault(SpuFault::RefusedMfcCommand(command));
        assert_eq!(outcome, expected);
        assert_eq!((state.channels.clone(), state.reservation()), before);
        assert_eq!(state.take_mfc_address(), None, "{refusal}");
        assert_eq!(state.take_entry_writes(), [], "{refusal}");
    }
}

#[test]
fn a_command_to_a_full_queue_waits_for_a_slot() {
    let mut state = state(0, 0);
    state.channels.cmd_queue_free = 0;
    // The MFC does not take the command yet, so nothing refuses its address.
    state.channels.mfc_eah = 0;
    let outcome = execute_mfc_cmd(MFC_GETLLAR, &mut state, UNIT, &Pages);
    let stall = SpuStepOutcome::Yield {
        effects: vec![],
        reason: YieldReason::ChannelStall,
    };
    assert_eq!(outcome, stall);
}
