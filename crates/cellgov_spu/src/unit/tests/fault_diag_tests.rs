//! An address-bearing SPU fault carries its address whole in
//! `faulting_ea`. An MFC address that does not translate queues an
//! invalid command, whose error carries the address whole.

use crate::fault_codes::{FAULT_DETAIL_MASK, FAULT_LS_OUT_OF_RANGE};
use crate::SpuExecutionUnit;
use cellgov_effects::{Effect, FaultKind};
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{MFC_CMD, MFC_GET, MFC_GETLLAR};
use cellgov_time::Budget;

use crate::test_asm::{il, wrch};

const UNIT: u64 = 7;
const MEM_BYTES: usize = 0x2000;

/// An address no region backs.
const UNMAPPED_EA: u64 = 0x9_0000;

/// A unit whose local store holds `il $10, cmd; wrch $ch21, $10` and
/// whose MFC channels name `ea`, `lsa` and `size`.
fn unit_issuing(cmd: u32, ea: u64, lsa: u32, size: u32) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    let s = unit.state_mut();
    s.channels.mfc_lsa = lsa;
    s.channels.mfc_eah = (ea >> 32) as u32;
    s.channels.mfc_eal = ea as u32;
    s.channels.mfc_size = size;
    s.channels.mfc_tag_id = 0;
    s.ls[0..4].copy_from_slice(&il(10, cmd).to_be_bytes());
    s.ls[4..8].copy_from_slice(&wrch(MFC_CMD, 10).to_be_bytes());
    unit
}

fn run_once(unit: &mut SpuExecutionUnit, mem: &GuestMemory) -> ExecutionStepResult {
    let ctx = ExecutionContext::new(mem);
    let mut effects: Vec<Effect> = Vec::new();
    unit.run_until_yield(Budget::new(100), &ctx, &mut effects)
}

fn class_of(result: &ExecutionStepResult) -> u32 {
    match result.fault {
        Some(FaultKind::Guest(code)) => code & !FAULT_DETAIL_MASK,
        other => panic!("expected a guest fault, got {other:?}"),
    }
}

/// The error of the invalid command in `effects`, if any.
fn queued_error(effects: &[Effect]) -> Option<cellgov_dma::MfcCommandError> {
    effects.iter().find_map(|e| match e {
        Effect::MfcInvalidCommand { command, .. } => Some(command.error),
        _ => None,
    })
}

fn run_collecting(unit: &mut SpuExecutionUnit, mem: &GuestMemory) -> Vec<Effect> {
    let ctx = ExecutionContext::new(mem);
    let mut effects: Vec<Effect> = Vec::new();
    unit.run_until_yield(Budget::new(100), &ctx, &mut effects);
    effects
}

/// The command error carries the whole line address, which the 16-bit
/// detail half cannot hold. The line lies on a page that no region holds,
/// in a segment that holds one, so the fault is the data-storage fault of
/// the `spu_mfc_getllar_unmapped` console capture.
///
/// [CBEA p:120 s:9.1.7] a mapping fault raises the MFC data-storage interrupt.
#[test]
fn a_refused_getllar_carries_the_line_address_whole() {
    let mem = GuestMemory::new(MEM_BYTES);
    let mut unit = unit_issuing(MFC_GETLLAR, UNMAPPED_EA, 0x200, 128);
    assert_eq!(
        queued_error(&run_collecting(&mut unit, &mem)),
        Some(cellgov_dma::MfcCommandError::DataStorage { ea: UNMAPPED_EA })
    );
}

/// A range past 2^64 names no segment.
///
/// [CBEA p:120 s:9.1.7] a segment fault suspends the queue and raises the MFC data-segment interrupt.
#[test]
fn a_get_whose_source_runs_past_the_address_space_queues_a_data_segment_exception() {
    let mem = GuestMemory::new(MEM_BYTES);
    // ea + 64 carries out of the 64-bit space.
    let mut unit = unit_issuing(MFC_GET, u64::MAX - 0x3F, 0x200, 64);
    assert_eq!(
        queued_error(&run_collecting(&mut unit, &mem)),
        Some(cellgov_dma::MfcCommandError::DataSegment {
            ea: u64::MAX - 0x3F
        })
    );
}

#[test]
fn a_load_past_a_short_local_store_carries_its_operand_whole() {
    // lqa rt=3, imm=0x7FFE: 0x7FFE << 2 = 0x1FFF8, past a 64 KB store.
    let raw = (0x061u32 << 23) | 3 | ((0x7FFEu32 & 0xFFFF) << 7);
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    unit.state_mut().ls.truncate(0x1_0000);
    unit.state_mut().ls[0..4].copy_from_slice(&raw.to_be_bytes());
    let mem = GuestMemory::new(16);
    let result = run_once(&mut unit, &mem);

    assert_eq!(class_of(&result), FAULT_LS_OUT_OF_RANGE);
    assert_eq!(result.local_diagnostics.faulting_ea, Some(0x1_FFF8));
}

/// The fetch address is the program counter, which `pc` already carries.
#[test]
fn a_fetch_past_local_store_carries_its_pc_and_no_access_address() {
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    unit.state_mut().pc = 0x3_FFFC;
    // Shorten the store so the fetch at the pc escapes it.
    unit.state_mut().ls.truncate(0x3_FF00);
    let mem = GuestMemory::new(16);
    let result = run_once(&mut unit, &mem);

    assert_eq!(class_of(&result), FAULT_LS_OUT_OF_RANGE);
    assert_eq!(result.local_diagnostics.pc, Some(0x3_FFFC));
    assert_eq!(result.local_diagnostics.faulting_ea, None);
}

#[test]
fn an_spu_fault_populates_no_register_dump() {
    // lqa rt=3, imm=0x7FFE: past a 64 KB store.
    let raw = (0x061u32 << 23) | 3 | ((0x7FFEu32 & 0xFFFF) << 7);
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    unit.state_mut().ls.truncate(0x1_0000);
    unit.state_mut().ls[0..4].copy_from_slice(&raw.to_be_bytes());
    let mem = GuestMemory::new(16);
    let result = run_once(&mut unit, &mem);

    assert_eq!(result.yield_reason, YieldReason::Fault);
    assert_eq!(result.local_diagnostics.fault_regs, None);
}
