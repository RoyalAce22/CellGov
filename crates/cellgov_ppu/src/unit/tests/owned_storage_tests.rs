//! An access to a byte of guest memory that a device owns stops at that
//! byte with its addresses, on a translating thread and on one that does
//! not translate. The bytes beside it load as usual.

use crate::fault_codes::{FAULT_DEVICE_OWNED_STORAGE, FAULT_UNSOURCED_STORAGE};
use crate::mmu::Partition;
use crate::supervisor::{SlbEntry, SupervisorState};
use crate::*;
use cellgov_effects::{Effect, FaultKind};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit};
use cellgov_mem::{
    ByteRange, DmaView, GuestAddr, GuestMemory, OwnedBytes, RegisterStore, RegisterWord,
};
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_DR, MSR_IR, MSR_SF, SLB_VALID};
use cellgov_time::Budget;

/// The page table: 2^11 groups from 256 KB.
const HTAB: u64 = 0x4_0000;
/// The segment the SLB maps: EA 0xC000_0000, VSID 0x123.
const SEGMENT: u64 = 0xC000_0000;
const VSID: u64 = 0x123;
/// The code page: page 0 of the segment, at real 0x3000.
const CODE_RA: u64 = 0x3000;
/// Page 4 of the segment maps the real page [`DATA_RA`].
const PAGE: u64 = 4;
const PAGE_EA: u64 = SEGMENT + (PAGE << 12);
const DATA_RA: u64 = 0x5000;
/// The offset in the data page of the first owned byte.
const OWNED_OFFSET: u64 = 0x80;
const OWNED_LEN: u64 = 8;
/// The register file of the device that owns the bytes.
const SPAN: u64 = 0x9_0000;
/// PP = 2: loads and stores for both keys.
const PP_READ_WRITE: u64 = 0b10;

/// `lbz`, `lhz`, `lwz` and `ld` of `r4` from `0(r5)`.
const LOADS: [u32; 4] = [
    (34 << 26) | (4 << 21) | (5 << 16),
    (40 << 26) | (4 << 21) | (5 << 16),
    (32 << 26) | (4 << 21) | (5 << 16),
    (58 << 26) | (4 << 21) | (5 << 16),
];

/// `stb`, `sth`, `stw` and `std` of `r4` to `0(r5)`.
const STORES: [u32; 4] = [
    (38 << 26) | (4 << 21) | (5 << 16),
    (44 << 26) | (4 << 21) | (5 << 16),
    (36 << 26) | (4 << 21) | (5 << 16),
    (62 << 26) | (4 << 21) | (5 << 16),
];

/// `lwz r4,0(r5)`.
const LWZ: u32 = LOADS[2];

fn put(mem: &mut GuestMemory, at: u64, bytes: &[u8]) {
    let range = ByteRange::new(GuestAddr::new(at), bytes.len() as u64).unwrap();
    mem.apply_commit(range, bytes).unwrap();
}

fn map_page(mem: &mut GuestMemory, index: u64, ra: u64) {
    let pteg = HTAB + ((VSID ^ index) & 0x7FF) * 128;
    put(mem, pteg, &((VSID << 12) | 1).to_be_bytes());
    put(mem, pteg + 8, &(ra | PP_READ_WRITE).to_be_bytes());
}

fn refuse(_: &mut [RegisterWord], _: usize, _: RegisterStore, _: DmaView<'_>) -> bool {
    false
}

/// The 8 bytes at the value of the file's one word.
fn at_word(words: &[RegisterWord]) -> OwnedBytes {
    ByteRange::new(GuestAddr::new(u64::from(words[0].value)), OWNED_LEN)
        .map_or(OwnedBytes::Unnamed, OwnedBytes::Range)
}

/// 512 KB of memory with the page table, `code` at [`CODE_RA`], and a
/// device that owns the bytes from real `DATA_RA + OWNED_OFFSET`.
fn memory(code: &[u32]) -> GuestMemory {
    let mut mem = GuestMemory::new(0x8_0000);
    map_page(&mut mem, 0, CODE_RA);
    map_page(&mut mem, PAGE, DATA_RA);
    for (i, word) in code.iter().enumerate() {
        put(&mut mem, CODE_RA + 4 * i as u64, &word.to_be_bytes());
    }
    put(&mut mem, DATA_RA + OWNED_OFFSET - 4, &[0x11; 4]);
    mem.declare_unmodelled(SPAN, 0x1000).unwrap();
    let owned = RegisterWord::known((DATA_RA + OWNED_OFFSET) as u32);
    mem.declare_registers(&[(SPAN, owned)], refuse).unwrap();
    mem.declare_register_owner(SPAN, at_word).unwrap();
    mem
}

fn kernel_unit() -> PpuExecutionUnit {
    let mut sup = SupervisorState::new(MSR_SF | MSR_IR | MSR_DR);
    sup.slb[0] = SlbEntry {
        esid_v: SEGMENT | SLB_VALID,
        vsid_flags: VSID << 12,
    };
    sup.partition = Partition::new(HTAB, 1 << 62, 0, Partition::INITIAL.lb()).unwrap();
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().set_supervisor(Some(sup));
    unit.state_mut().pc = SEGMENT;
    unit
}

/// Runs `unit` for one instruction on `mem` with r5 at `at`.
fn run(
    mut unit: PpuExecutionUnit,
    mem: &GuestMemory,
    at: u64,
) -> (ExecutionStepResult, Vec<Effect>, PpuExecutionUnit) {
    unit.state_mut().set_gpr(4, 0x0102_0304_0506_0708);
    unit.state_mut().set_gpr(5, at);
    let mut effects = Vec::new();
    let r = unit.run_until_yield(Budget::new(1), &ExecutionContext::new(mem), &mut effects);
    (r, effects, unit)
}

/// The run's fault code, faulting EA, faulting real address and
/// interrupt vector.
fn stop(r: &ExecutionStepResult) -> (Option<FaultKind>, Option<u64>, Option<u64>, Option<u64>) {
    let d = &r.local_diagnostics;
    (
        r.fault,
        d.faulting_ea,
        d.faulting_ra,
        d.interrupt.map(|i| i.vector),
    )
}

fn writes(effects: &[Effect]) -> usize {
    effects
        .iter()
        .filter(|e| {
            matches!(e, Effect::SharedWriteIntent { range, .. }
            if !(HTAB..HTAB + 0x4_0000).contains(&range.start().raw()))
        })
        .count()
}

#[test]
fn a_translated_load_or_store_of_an_owned_byte_stops_there() {
    let insns: Vec<u32> = LOADS.iter().chain(&STORES).copied().collect();
    assert_eq!(insns.len(), 8);
    for insn in insns {
        let mem = memory(&[insn]);
        let (r, effects, _) = run(kernel_unit(), &mem, PAGE_EA + OWNED_OFFSET);
        assert_eq!(
            stop(&r),
            (
                Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
                Some(PAGE_EA + OWNED_OFFSET),
                Some(DATA_RA + OWNED_OFFSET),
                None
            ),
            "insn {insn:#010x}"
        );
        assert_eq!(writes(&effects), 0, "insn {insn:#010x}");
    }
}

#[test]
fn a_translated_load_that_runs_into_owned_bytes_stops_at_the_first_one() {
    let mem = memory(&[LOADS[3]]);
    let (r, _, _) = run(kernel_unit(), &mem, PAGE_EA + OWNED_OFFSET - 4);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
            Some(PAGE_EA + OWNED_OFFSET),
            Some(DATA_RA + OWNED_OFFSET),
            None
        )
    );
}

#[test]
fn a_translated_load_beside_owned_bytes_reads_them() {
    let mem = memory(&[LWZ]);
    let (r, _, unit) = run(kernel_unit(), &mem, PAGE_EA + OWNED_OFFSET - 4);
    assert_eq!(r.fault, None);
    assert_eq!(unit.state().gpr[4], 0x1111_1111);
}

#[test]
fn a_load_of_an_owned_byte_on_a_thread_that_does_not_translate_stops_there() {
    let mem = memory(&[LWZ]);
    let mut unit = PpuExecutionUnit::new(UnitId::new(0));
    unit.state_mut().pc = CODE_RA;
    let (r, _, _) = run(unit, &mem, DATA_RA + OWNED_OFFSET + 4);
    assert_eq!(
        stop(&r),
        (
            Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
            Some(DATA_RA + OWNED_OFFSET + 4),
            Some(DATA_RA + OWNED_OFFSET + 4),
            None
        )
    );
}

#[test]
fn a_load_or_store_of_an_owned_byte_on_a_thread_that_does_not_translate_stops_there() {
    let insns: Vec<u32> = LOADS.iter().chain(&STORES).copied().collect();
    assert_eq!(insns.len(), 8);
    for insn in insns {
        let mem = memory(&[insn]);
        let mut unit = PpuExecutionUnit::new(UnitId::new(0));
        unit.state_mut().pc = CODE_RA;
        let (r, effects, _) = run(unit, &mem, DATA_RA + OWNED_OFFSET);
        assert_eq!(
            stop(&r),
            (
                Some(FaultKind::Guest(FAULT_DEVICE_OWNED_STORAGE)),
                Some(DATA_RA + OWNED_OFFSET),
                Some(DATA_RA + OWNED_OFFSET),
                None
            ),
            "insn {insn:#010x}"
        );
        assert_eq!(writes(&effects), 0, "insn {insn:#010x}");
    }
}

#[test]
fn the_owned_and_the_unsourced_stop_are_the_unmodelled_class_with_their_details() {
    use crate::exec::PpuFault;
    let rows = [
        (
            "device owned",
            PpuFault::DeviceOwnedStorage { ea: 1, ra: 2 },
            FAULT_DEVICE_OWNED_STORAGE,
            0x0117_0002,
        ),
        (
            "unsourced",
            PpuFault::UnsourcedStorage { ea: 1, ra: 2 },
            FAULT_UNSOURCED_STORAGE,
            0x0117_0005,
        ),
    ];
    for (name, fault, constant, code) in rows {
        assert_eq!(constant, code, "{name}");
        assert_eq!(fault.guest_code(), code, "{name}");
        assert_eq!(fault.class(), PpuFaultClass::Unmodelled, "{name}");
        assert_eq!(
            PpuFaultClass::of_code(constant),
            Some(PpuFaultClass::Unmodelled),
            "{name}"
        );
    }
}

#[path = "owned_table_tests.rs"]
mod owned_table_tests;

#[path = "owned_access_tests.rs"]
mod owned_access_tests;

#[path = "owned_table_half_tests.rs"]
mod owned_table_half_tests;

#[path = "unsourced_storage_tests.rs"]
mod unsourced_storage_tests;

#[path = "unmodelled_block_tests.rs"]
mod unmodelled_block_tests;
