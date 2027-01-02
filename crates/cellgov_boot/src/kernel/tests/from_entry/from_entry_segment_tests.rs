//! A program segment request of a supervisor program: the SPE reads and
//! writes through the SLB of `set_slb_for_logical_spu` and the page table
//! that `write_htab_entry` fills.

use std::sync::Arc;

use cellgov_core::{Runtime, RuntimeMode};
use cellgov_lv1::{
    LogicalSpe, RefusedSegment, SegmentRefusal, SegmentRequest, SegmentService, SegmentStart,
    SegmentStep, SpeChange, SHADOW_STORAGE_BASE,
};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ps3_abi::format::elf::{ET_EXEC, ET_PRX};
use cellgov_ps3_abi::hw::ppu_mmu::{PTE_C, PTE_R};
use cellgov_ps3_abi::lv1::call::{
    AUTHENTICATE_PROGRAM_SEGMENT, CLEAR_SPE_INTERRUPT_STATUS, CONSTRUCT_VIRTUAL_ADDRESS_SPACE,
    GET_SPE_INTERRUPT_STATUS, LOGICAL_SPU_GET_MFC_CONTROL, SELECT_VIRTUAL_ADDRESS_SPACE,
    SET_SLB_FOR_LOGICAL_SPU, WRITE_HTAB_ENTRY,
};
use cellgov_ps3_abi::lv1::page_table::PTE_M;

use super::page_table::{
    hypercall, li, lis, ori, vas_id, DATA_PAGE, DATA_RA_HIGH, ESID_EA, PP_READ_WRITE, SLOT, VSID,
};
use super::*;
use crate::kernel::from_entry::{run_started_kernel, start_kernel, Threads};
use crate::kernel::{KernelRun, KernelServices};

/// The spe id of the kernel's type 1 SPE (`GAME_OS_SPE_CALLS`).
const SPE: u32 = 11;

/// The structures in the data page, by offset. The parameter block is at 0.
const HEADER: u32 = 0x100;
const QUEUE: u32 = 0x180;
const RECORD: u32 = 0x200;
const COMMAND: u32 = 0x240;
const DATA: u32 = 0x280;
const DESTINATION: u32 = 0x300;

/// The plain bytes of [`GivesMarker`].
const MARKER: &[u8; 16] = &[
    0x9D, 0xE3, 0xB7, 0xC5, 0xF1, 0x8B, 0xD9, 0xA7, 0xCE, 0x97, 0xEB, 0xB3, 0xD5, 0xF7, 0x8F, 0xAD,
];

struct GivesMarker;

impl SegmentService for GivesMarker {
    fn identity(&self) -> [u8; 32] {
        [3; 32]
    }
    fn start(&self, _: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        Ok(SegmentStart::default())
    }
    fn plain_bytes(&self, _: &SegmentRequest, _: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        Ok(MARKER.to_vec())
    }
}

struct GivesRecord;

impl SegmentService for GivesRecord {
    fn identity(&self) -> [u8; 32] {
        [2; 32]
    }
    fn start(&self, request: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        assert_eq!(request.header().len(), 0x40);
        Ok(SegmentStart {
            capability: Some([0xAB; 32]),
        })
    }
    fn plain_bytes(&self, _: &SegmentRequest, _: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        Err(SegmentRefusal::NoKey)
    }
}

struct RefusesStart;

impl SegmentService for RefusesStart {
    fn identity(&self) -> [u8; 32] {
        [4; 32]
    }
    fn start(&self, _: &SegmentRequest) -> Result<SegmentStart, SegmentRefusal> {
        Err(SegmentRefusal::NoKey)
    }
    fn plain_bytes(&self, _: &SegmentRequest, _: &[u8]) -> Result<Vec<u8>, SegmentRefusal> {
        unreachable!("the service accepts no request")
    }
}

/// The words of a program that starts the request of the data page and then
/// runs `after`. The words of that page, with the fields `queued`, follow.
fn program(after: &[u32], queued: &[(u32, u32)]) -> Vec<u32> {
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
    code.extend(after);
    code.push(B_SELF);
    // The code starts at real address 0x104.
    code.resize((((DATA_RA_HIGH << 16) - 0x104) / 4) as usize, 0);
    let mut page = vec![0; 0x100];
    let addresses = [
        (0x0C, HEADER),
        (0x14, QUEUE),
        (0x24, DESTINATION),
        (0x2C, RECORD),
    ];
    for (field, offset) in addresses {
        page[field / 4] = ea_low(offset);
    }
    // The low word of the header's size, a doubleword at its byte 16.
    page[(HEADER / 4 + 5) as usize] = 0x40;
    for &(field, word) in queued {
        page[(field / 4) as usize] = word;
    }
    code.extend(page);
    code
}

/// The low word of the effective address of `offset` in the data page. The
/// high word is 0.
fn ea_low(offset: u32) -> u32 {
    ESID_EA << 16 | DATA_PAGE | offset
}

/// The runtime of the kernel ELF `elf`, with the kernel's type 1 SPE already
/// constructed.
fn runtime_with_spe(elf: &[u8]) -> (Runtime, Threads) {
    let (mut rt, threads) = start_kernel(elf, "4.93", 20_000).unwrap();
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
    (rt, threads)
}

#[test]
fn an_spe_reaches_its_request_through_its_slb_and_the_page_table() {
    let (mut rt, _) = runtime_with_spe(&kernel_elf(&program(&[], &[])));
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
    assert_eq!(read(page + u64::from(RECORD), 32), [0xAB; 32]);
    let table = rt.hypervisor().address_spaces();
    let table = table.table_real(u64::from(vas_id())).unwrap();
    let entry = table + u64::from(SLOT) * 16 + 8;
    let written = page | PTE_M | u64::from(PP_READ_WRITE);
    assert_eq!(read(entry, 8), (written | PTE_R | PTE_C).to_be_bytes());
}

/// The kernel ELF of a program that requests a segment of one block. The
/// segment is of an ELF with the type `e_type`.
///
/// The program waits for the mailbox interrupt of the start, reads the word
/// and clears the interrupt. The block is in the queue before the call.
fn one_block_elf(e_type: u16) -> Vec<u8> {
    const CMPLDI_R4_0: u32 = 0x2824_0000;
    const BEQ_BACK_5: u32 = 0x4182_FFEC;
    let mut after = vec![li(3, SPE), li(4, 2)];
    after.extend(hypercall(GET_SPE_INTERRUPT_STATUS));
    after.extend([CMPLDI_R4_0, BEQ_BACK_5, li(3, SPE), li(4, 0x4000)]);
    after.extend(hypercall(LOGICAL_SPU_GET_MFC_CONTROL));
    after.extend([li(3, SPE), li(4, 2), li(5, 1)]);
    after.extend(hypercall(CLEAR_SPE_INTERRUPT_STATUS));
    let queued = [
        // The program header is at +0x10, so `p_filesz` is at +0x30.
        (HEADER + 0x3C, 0x10),
        // The value of `p_filesz` is also the offset of the ELF header, 0x10,
        // so `e_type` is at +0x20.
        (HEADER + 0x34, MARKER.len() as u32),
        (HEADER + 0x20, u32::from(e_type) << 16),
        (QUEUE + 4, ea_low(COMMAND)),
        (COMMAND + 4, MARKER.len() as u32),
        (COMMAND + 12, ea_low(DATA)),
        (COMMAND + 16, 0x0001_00FF),
        (COMMAND + 20, 0x1000),
    ];
    kernel_elf(&program(&after, &queued))
}

/// Runs [`one_block_elf`] in `rt` with the service `segments`. Gives the run
/// and the bytes at the destination.
fn run_one_block(
    rt: &mut Runtime,
    threads: Threads,
    segments: Arc<dyn SegmentService>,
) -> (KernelRun, Vec<u8>) {
    let services = KernelServices {
        segments: Some(segments),
        ..KernelServices::default()
    };
    services.install(rt);
    let run = run_started_kernel(rt, "4.93", threads);
    assert_eq!(run.stop, KernelRunStop::StepCap);
    let at = u64::from(DATA_RA_HIGH << 16 | DESTINATION);
    let range = ByteRange::new(GuestAddr::new(at), MARKER.len() as u64).unwrap();
    (run, rt.memory().read(range).unwrap().into_owned())
}

#[test]
fn a_run_gives_each_request_that_its_service_refused() {
    let (mut rt, threads) = runtime_with_spe(&one_block_elf(ET_PRX));
    let (run, landed) = run_one_block(&mut rt, threads, Arc::new(GivesRecord));
    let refused = RefusedSegment {
        spe: u64::from(SPE),
        segment: 0,
        reason: SegmentRefusal::NoKey,
    };
    assert_eq!(run.refused_segments, [refused]);
    assert_eq!(run.segment_service, Some(GivesRecord.identity()));
    assert_eq!(landed, [0; MARKER.len()]);
    let header = u64::from(DATA_RA_HIGH << 16 | HEADER);
    let header = ByteRange::new(GuestAddr::new(header), 0x40).unwrap();
    let opened = run.last_opened_module.as_ref().expect("a request");
    assert_eq!(opened.header(), &*rt.memory().read(header).unwrap());
    assert_eq!(run.last_opened_program, None);

    let (mut rt, threads) = runtime_with_spe(&one_block_elf(ET_PRX));
    let (run, _) = run_one_block(&mut rt, threads, Arc::new(RefusesStart));
    assert_eq!(run.refused_segments, [refused]);
    assert_eq!(run.last_opened_module, None);
}

#[test]
fn a_run_that_loads_a_segment_holds_none_of_its_bytes_in_its_records() {
    let (mut rt, threads) = runtime_with_spe(&one_block_elf(ET_EXEC));
    rt.set_mode(RuntimeMode::FullTrace);
    let (run, landed) = run_one_block(&mut rt, threads, Arc::new(GivesMarker));
    assert_eq!(landed, MARKER);
    assert_eq!(run.refused_segments, []);
    let header = u64::from(DATA_RA_HIGH << 16 | HEADER);
    let header = ByteRange::new(GuestAddr::new(header), 0x40).unwrap();
    let opened = run.last_opened_program.as_ref().expect("a request");
    assert_eq!(opened.header(), &*rt.memory().read(header).unwrap());
    assert_eq!(run.last_opened_module, None);

    let texts = [format!("{run:?}"), format!("{:?}", rt.hypervisor())];
    let records = [rt.trace().bytes(), rt.zoom_trace().bytes()]
        .into_iter()
        .chain(texts.iter().map(String::as_bytes));
    for (index, record) in records.enumerate() {
        for part in MARKER.as_chunks::<4>().0 {
            let hex: String = part.iter().map(|byte| format!("{byte:02x}")).collect();
            let list = format!("{part:?}");
            let forms = [
                &part[..],
                hex.as_bytes(),
                list.trim_matches(['[', ']']).as_bytes(),
            ];
            for form in forms {
                let mut windows = record.windows(form.len());
                let found = windows.any(|bytes| bytes.eq_ignore_ascii_case(form));
                assert!(!found, "record {index} holds {part:?}");
            }
        }
    }
    assert!(!rt.trace().bytes().is_empty());
}
