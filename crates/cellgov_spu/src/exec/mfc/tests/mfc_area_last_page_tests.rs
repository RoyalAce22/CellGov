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

/// An MFC that translates the addresses of the last page only.
#[derive(Debug)]
struct LastPage;

impl AreaMfc for LastPage {
    fn queues_run(&self) -> bool {
        true
    }

    fn main_storage(
        &self,
        ea: u64,
        len: u64,
        _access: MfcAccess,
    ) -> Result<AreaMainStorage, MfcRefusal> {
        let offset = ea
            .checked_sub(LAST_PAGE_EA)
            .ok_or(MfcRefusal::Unmodelled("no page"))?;
        Ok(AreaMainStorage {
            range: ByteRange::new(GuestAddr::new(LAST_PAGE_REAL + offset), len).unwrap(),
            caching_inhibited: false,
            entry_writes: vec![],
        })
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
        ranges.push((main.start().raw() - LAST_PAGE_REAL, main.length()));
    }
    ranges
}

/// [CBEA p:120 s:9.1.7] the MFC translates the effective address of a command.
#[test]
fn a_transfer_that_ends_at_the_last_effective_address_moves_the_end_of_its_real_page() {
    // The command, the low word of its address, its size, and the real ranges.
    let rows = [
        (MFC_GET, 0xFFFF_FFF0, 16, vec![(0xFF0, 16)]),
        (MFC_GETL, LIST, 16, vec![(0xFE0, 16), (0xFF0, 16)]),
        (MFC_PUT, 0xFFFF_FFF0, 16, vec![(0xFF0, 16)]),
        (MFC_PUT, 0xFFFF_FFFF, 1, vec![(0xFFF, 1)]),
        (MFC_PUTL, LIST, 16, vec![(0xFE0, 16), (0xFF0, 16)]),
        // The block that holds the address is the last one.
        (MFC_SDCRZ, 0xFFFF_FFC0, 128, vec![(0xF80, 128)]),
    ];
    for (command, eal, size, real) in rows {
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
        let (offset, len) = *real.last().unwrap();
        let last = last_translated_address(LAST_PAGE_EA + offset, len);
        assert_eq!(state.take_mfc_address(), Some(last), "{command:#x}");
    }
}
