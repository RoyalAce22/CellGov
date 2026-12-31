//! The MFC commands of an SPU behind an area whose main storage ends at 2^64,
//! the end of the effective addresses, in a page that translates.

use cellgov_event::UnitId;
use cellgov_exec::{AreaMainStorage, MfcRefusal};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::spu::*;

use super::super::command::execute_mfc_cmd;
use super::*;

const LAST_PAGE_EA: u64 = 0xFFFF_FFFF_FFFF_F000;
const LAST_PAGE_REAL: u64 = 0x1_0000_7000;
const DATA: u32 = 0x400;
const LIST: u32 = 0x800;

/// The page before the last one. Its real page does not touch the real page
/// of the last one.
const PAGE_BEFORE_EA: u64 = LAST_PAGE_EA - 0x1000;
const PAGE_BEFORE_REAL: u64 = LAST_PAGE_REAL + 0x3000;

/// The byte of the page table that an access to the real page at `real`
/// changes. It stands for the entry of that page.
fn entry_byte(real: u64) -> (ByteRange, u8) {
    (ByteRange::new(GuestAddr::new(real), 1).unwrap(), 0x80)
}

/// An MFC that translates the addresses of the last two pages only.
#[derive(Debug)]
struct LastPage;

impl AreaMfc for LastPage {
    fn queues_run(&self) -> bool {
        true
    }

    fn main_storage_pages(
        &self,
        ea: u64,
        len: u64,
        _access: MfcAccess,
    ) -> Result<Vec<AreaMainStorage>, MfcRefusal> {
        let (mut at, mut left) = (ea, len);
        let mut pages = Vec::new();
        while left > 0 {
            let real = match at & !0xFFF {
                PAGE_BEFORE_EA => PAGE_BEFORE_REAL,
                LAST_PAGE_EA => LAST_PAGE_REAL,
                _ => return Err(MfcRefusal::Unmodelled("no page")),
            };
            let offset = at & 0xFFF;
            let part = left.min(0x1000 - offset);
            pages.push(AreaMainStorage {
                range: ByteRange::new(GuestAddr::new(real + offset), part).unwrap(),
                caching_inhibited: false,
                entry_writes: vec![entry_byte(real)],
            });
            at = at.wrapping_add(part);
            left -= part;
        }
        Ok(pages)
    }

    fn queued_byte(&self, _put: &DmaRequest, lsa: u32) -> Result<(), MfcRefusal> {
        Err(MfcRefusal::UnwrittenLocalStore(lsa))
    }
}

impl MainStorage for LastPage {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn read_only(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn mfc_unmapped(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn area_mfc(&self) -> Option<&dyn AreaMfc> {
        Some(self)
    }
}

/// The offset from [`LAST_PAGE_REAL`] and the length of the main storage of
/// each transfer that `outcome` queues.
fn moved(outcome: &SpuStepOutcome) -> Vec<(u64, u64)> {
    let mut ranges = Vec::new();
    for effect in outcome.effects() {
        let Effect::DmaEnqueue { request, payload } = effect else {
            panic!("no transfer: {effect:?}");
        };
        let main = request
            .main_storage_write()
            .or_else(|| request.main_storage_read(payload.is_some()))
            .unwrap();
        if let Some(bytes) = payload {
            assert_eq!(bytes.len() as u64, main.length(), "{request:?}");
        }
        ranges.push((main.start().raw() - LAST_PAGE_REAL, main.length()));
    }
    ranges
}

/// [CBEA p:120 s:9.1.7] the MFC translates the effective address of a command.
#[test]
fn a_transfer_that_ends_at_the_last_effective_address_moves_the_end_of_its_real_page() {
    // The command, the low word of its address, its size, the real ranges,
    // and the low 16 bits of the word in MFC_DAR, whose other bits are 1.
    let rows = [
        (
            MFC_GET,
            0xFFFF_EFC0,
            0x1040,
            vec![(0x3FC0, 0x40), (0, 0x1000)],
            0xFF80,
        ),
        (MFC_GET, 0xFFFF_FFF0, 16, vec![(0xFF0, 16)], 0xFFF0),
        (MFC_GETL, LIST, 16, vec![(0xFE0, 16), (0xFF0, 16)], 0xFFF0),
        (MFC_PUT, 0xFFFF_FFF0, 16, vec![(0xFF0, 16)], 0xFFF0),
        (MFC_PUT, 0xFFFF_FFFF, 1, vec![(0xFFF, 1)], 0xFFFF),
        (MFC_PUTL, LIST, 16, vec![(0xFE0, 16), (0xFF0, 16)], 0xFFF0),
        // The blocks start in the page before the last one.
        (
            MFC_SDCRZ,
            0xFFFF_EF80,
            0x1080,
            vec![(0x3F80, 0x80), (0, 0x1000)],
            0xFF80,
        ),
        // The block that holds the address is the last one.
        (MFC_SDCRZ, 0xFFFF_FFC0, 128, vec![(0xF80, 128)], 0xFF80),
    ];
    for (command, eal, size, real, dar) in rows {
        let mut state = SpuState::new();
        state.enter_area();
        state.write_ls_wrapped(DATA, &[7; 128]);
        for (at, word) in (LIST..)
            .step_by(4)
            .zip([16, 0xFFFF_FFE0, 16, 0xFFFF_FFF0u32])
        {
            state.write_ls_wrapped(at, &word.to_be_bytes());
        }
        let channels = &mut state.channels;
        channels.cmd_queue_free = MFC_SPU_QUEUE_DEPTH;
        channels.mfc_lsa = DATA | (eal & 0xF);
        channels.mfc_eah = u32::MAX;
        channels.mfc_eal = eal;
        channels.mfc_size = size;
        let outcome = execute_mfc_cmd(command, &mut state, UnitId::new(4), &LastPage);
        assert_eq!(moved(&outcome), real, "{command:#x} {eal:#x}");
        let last = 0xFFFF_FFFF_FFFF_0000 | dar;
        assert_eq!(
            state.take_mfc_address(),
            Some(last),
            "{command:#x} {eal:#x}"
        );
        // One access to the page of each part.
        let entries: Vec<_> = real
            .iter()
            .map(|&(offset, _)| entry_byte(LAST_PAGE_REAL + (offset & !0xFFF)))
            .collect();
        assert_eq!(state.take_entry_writes(), entries, "{command:#x} {eal:#x}");
    }
}
