//! A program segment request of a supervisor program: the SPE reads and
//! writes through the SLB of `set_slb_for_logical_spu` and the page table
//! that `write_htab_entry` fills.

use std::sync::Arc;

use cellgov_core::Runtime;
use cellgov_lv1::{
    LogicalSpe, SegmentRefusal, SegmentRequest, SegmentService, SegmentStart, SegmentStep,
    SpeChange, SHADOW_STORAGE_BASE,
};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_C, PTE_R};
use cellgov_ps3_abi::lv1::call::{
    AUTHENTICATE_PROGRAM_SEGMENT, CONSTRUCT_VIRTUAL_ADDRESS_SPACE, SELECT_VIRTUAL_ADDRESS_SPACE,
    SET_SLB_FOR_LOGICAL_SPU, WRITE_HTAB_ENTRY,
};
use cellgov_ps3_abi::lv1::page_table::PTE_M;

use super::page_table::{
    hypercall, li, lis, ori, vas_id, DATA_PAGE, DATA_RA_HIGH, ESID_EA, PP_READ_WRITE, SLOT, VSID,
};
use super::*;
use crate::kernel::from_entry::start_kernel;

/// The spe id of the kernel's type 1 SPE (`GAME_OS_SPE_CALLS`).
const SPE: u32 = 11;

/// The structures in the data page, by offset. The parameter block is at 0.
const HEADER: u32 = 0x100;
const QUEUE: u32 = 0x180;
const RECORD: u32 = 0x200;

#[derive(Debug)]
struct GivesRecord;

impl SegmentService for GivesRecord {
    fn identity(&self) -> [u8; 32] {
        [2; 32]
    }
    fn start(&self, request: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        assert_eq!(request.header().len(), 0x40);
        Ok(SegmentStart {
            record: Some([0xAB; 64]),
        })
    }
    fn plain_bytes(&self, _: &SegmentRequest, _: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        Err(SegmentRefusal::NoKey)
    }
}

/// The program, which starts the request of the data page, and the words of
/// that page.
fn program() -> Vec<u32> {
    let mut code = vec![li(3, 0), li(4, 2), lis(5, 0x1014), SLDI_R5_32];
    code.extend(hypercall(CONSTRUCT_VIRTUAL_ADDRESS_SPACE));
    code.push(li(3, vas_id()));
    code.extend(hypercall(SELECT_VIRTUAL_ADDRESS_SPACE));
    // The page's entry, in slot 0 of its primary group.
    code.extend([
        li(3, 0),
        li(4, SLOT),
        lis(5, VSID >> 4),
        ori(5, 5, ((VSID & 0xF) << 12) | 1),
        lis(6, DATA_RA_HIGH),
        ori(6, 6, PP_READ_WRITE),
    ]);
    code.extend(hypercall(WRITE_HTAB_ENTRY));
    // Entry 0 of the SPE: the segment's ESID with V. `lis` extends the sign
    // of a halfword from 0x8000 up, so r6 gets 0 first and then `oris`.
    code.extend([
        li(3, SPE),
        li(4, 0),
        li(5, 0),
        li(6, 0),
        super::page_table::oris(6, 6, ESID_EA | 0x0800),
        lis(7, VSID >> 4),
        ori(7, 7, (VSID & 0xF) << 12),
    ]);
    code.extend(hypercall(SET_SLB_FOR_LOGICAL_SPU));
    code.extend([
        li(3, SPE),
        li(4, DATA_PAGE),
        super::page_table::oris(4, 4, ESID_EA),
    ]);
    code.extend(hypercall(AUTHENTICATE_PROGRAM_SEGMENT));
    code.push(B_SELF);
    // The code starts at real address 0x104.
    code.resize((((DATA_RA_HIGH << 16) - 0x104) / 4) as usize, 0);
    let ea = |offset| [0, ESID_EA << 16 | DATA_PAGE | offset];
    let mut page = vec![0; 0x80];
    page[2..4].copy_from_slice(&ea(HEADER));
    page[4..6].copy_from_slice(&ea(QUEUE));
    page[10..12].copy_from_slice(&ea(RECORD));
    // The header's size, at its byte 16.
    page[(HEADER / 4 + 5) as usize] = 0x40;
    code.extend(page);
    code
}

#[test]
fn an_spe_reaches_its_request_through_its_slb_and_the_page_table() {
    let (mut rt, _) = start_kernel(&kernel_elf(&program()), "4.93", 20_000).unwrap();
    let spe = LogicalSpe {
        id: u64::from(SPE),
        spe_type: 1,
        vas_id: u64::from(vas_id()),
        // The two regions lie outside the memory of the program.
        area: 0x4C00_0028_0000,
        shadow: 0x3000_0000_6000,
        shadow_real: SHADOW_STORAGE_BASE,
    };
    rt.apply_hypervisor_change_unchecked(SpeChange::Constructed(spe).into());
    rt.set_segment_service(Arc::new(GivesRecord));
    let waits = |rt: &Runtime| {
        let loads = rt.hypervisor().groups().spe().segments().loads();
        let load = loads.get(&u64::from(SPE));
        load.is_some_and(|load| load.step() == SegmentStep::Wait)
    };
    while !waits(&rt) {
        let mut step = rt.step().unwrap_or_else(|error| {
            panic!("{error:?}, {:?}", rt.hypervisor().refusal());
        });
        rt.commit_step(&mut step).unwrap();
    }
    let read = |at: u64, len: u64| {
        let range = ByteRange::new(GuestAddr::new(at), len).unwrap();
        rt.memory().read(range).unwrap().into_owned()
    };
    let page = u64::from(DATA_RA_HIGH) << 16;
    assert_eq!(read(page + u64::from(RECORD), 64), [0xAB; 64]);
    let table = rt.hypervisor().address_spaces();
    let table = table.table_real(u64::from(vas_id())).unwrap();
    let entry = table + u64::from(SLOT) * 16 + 8;
    let written = page | PTE_M | u64::from(PP_READ_WRITE);
    assert_eq!(read(entry, 8), (written | PTE_R | PTE_C).to_be_bytes());
}
