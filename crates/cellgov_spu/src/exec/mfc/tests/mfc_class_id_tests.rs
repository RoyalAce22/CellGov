//! Command-word tests with independent opcode, transfer-class and replacement-class fields.

use crate::SpuExecutionUnit;
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionUnit, YieldReason};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{MfcCmd, MFC_CMD, MFC_PUT, MFC_PUTLLC, SPU_LS_SIZE};
use cellgov_sync::{ReservationTable, ReservedLine};
use cellgov_time::Budget;

use crate::test_asm::{ilhu, iohl, wrch};

const UNIT: u64 = 7;
const MEM_BYTES: usize = 0x2000;

const TRANSFER_BYTES: u32 = 4;
const TRANSFER_EAL: u32 = 0x40;

/// A transfer class id the guest sets, in bits 0:7 of the word.
const TCLASS: u32 = 0x03;
/// A replacement class id the guest sets, in bits 8:15.
const RCLASS: u32 = 0x02;

fn unit_issuing(word: u32) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    let program = [
        ilhu(11, word >> 16),
        iohl(11, word & 0xFFFF),
        wrch(MFC_CMD, 11),
    ];
    let s = unit.state_mut();
    for (i, insn) in program.iter().enumerate() {
        s.ls[i * 4..i * 4 + 4].copy_from_slice(&insn.to_be_bytes());
    }
    s.channels.mfc_size = TRANSFER_BYTES;
    s.channels.mfc_eal = TRANSFER_EAL;
    unit
}

fn run_once(unit: &mut SpuExecutionUnit) -> (cellgov_exec::ExecutionStepResult, Vec<Effect>) {
    let mem = GuestMemory::new(MEM_BYTES);
    let ctx = ExecutionContext::new(&mem);
    let mut effects = Vec::new();
    let result = unit.run_until_yield(Budget::new(100), &ctx, &mut effects);
    // Step entry reads the clock to anchor the decrementer.
    effects.retain(|e| !matches!(e, Effect::ClockRead { .. }));
    (result, effects)
}

/// Runs a step with the committed reservation table naming this unit as the owner.
/// Step entry clears the unit's reservation if the table names a different owner.
fn run_once_holding(
    unit: &mut SpuExecutionUnit,
    line: ReservedLine,
) -> (cellgov_exec::ExecutionStepResult, Vec<Effect>) {
    let mem = GuestMemory::new(MEM_BYTES);
    let mut table = ReservationTable::new();
    table.insert_or_replace(UnitId::new(UNIT), line);
    let ctx = ExecutionContext::new(&mem).with_reservations(&table);
    let mut effects = Vec::new();
    let result = unit.run_until_yield(Budget::new(100), &ctx, &mut effects);
    effects.retain(|e| !matches!(e, Effect::ClockRead { .. }));
    (result, effects)
}

#[test]
fn the_program_builds_the_command_word_it_was_given() {
    let word = TCLASS << 24 | RCLASS << 16 | MFC_PUT;
    let mut unit = SpuExecutionUnit::new(UnitId::new(UNIT));
    let program = [ilhu(11, word >> 16), iohl(11, word & 0xFFFF)];
    let s = unit.state_mut();
    for (i, insn) in program.iter().enumerate() {
        s.ls[i * 4..i * 4 + 4].copy_from_slice(&insn.to_be_bytes());
    }
    let _ = run_once(&mut unit);

    assert_eq!(
        unit.state().reg_word(11),
        word,
        "the two immediates reach one 32-bit word",
    );
}

#[test]
fn each_field_reads_its_own_bits_of_the_word() {
    let raw = TCLASS << 24 | RCLASS << 16 | MFC_PUT;
    let word = MfcCmd::new(raw);

    assert_eq!(word.tclass_id(), TCLASS as u8, "TclassID is bits 0:7");
    assert_eq!(word.rclass_id(), RCLASS as u8, "RclassID is bits 8:15");
    assert_eq!(word.opcode(), MFC_PUT, "the opcode is bits 16:31");
    assert!(
        !word.names_a_reserved_opcode(),
        "and bit 16 is clear in a word that sets neither reserved bit",
    );
    assert_eq!(word.raw(), raw, "the word keeps what it was given");
}

#[test]
fn a_put_carrying_class_ids_is_still_a_put() {
    let word = TCLASS << 24 | RCLASS << 16 | MFC_PUT;
    let mut unit = unit_issuing(word);
    let (result, effects) = run_once(&mut unit);

    assert_eq!(
        result.yield_reason,
        YieldReason::DmaSubmitted,
        "the opcode names a put, so the command is enqueued",
    );
    assert!(
        matches!(effects.as_slice(), [Effect::DmaEnqueue { .. }]),
        "and the transfer it enqueued is the one the parameters staged: {effects:?}",
    );
}

#[test]
fn a_put_carrying_no_class_id_is_unchanged() {
    let mut unit = unit_issuing(MFC_PUT);
    let (result, _) = run_once(&mut unit);

    assert_eq!(result.yield_reason, YieldReason::DmaSubmitted);
}

#[test]
fn an_illegal_opcode_is_refused_whatever_its_class_ids() {
    let illegal: u32 = 0xD8;
    let word = TCLASS << 24 | RCLASS << 16 | illegal;
    let mut unit = unit_issuing(word);
    let (result, effects) = run_once(&mut unit);

    assert_eq!(result.yield_reason, YieldReason::DmaSubmitted);
    assert!(
        matches!(
            effects.as_slice(),
            [Effect::MfcInvalidCommand { command, .. }]
                if command.error == cellgov_dma::MfcCommandError::IllegalOpcode(illegal)
        ),
        "{effects:?}"
    );
}

/// Marks the last 16 bytes of local store 0xAA, and returns the `len`
/// bytes a transfer from there reads: those 16, then the start of local
/// store, which holds the program.
fn mark_the_wrap(unit: &mut SpuExecutionUnit, len: usize) -> Vec<u8> {
    let ls = &mut unit.state_mut().ls;
    ls[SPU_LS_SIZE - 16..].fill(0xAA);
    let mut wrapped = ls[SPU_LS_SIZE - 16..].to_vec();
    wrapped.extend_from_slice(&ls[..len - 16]);
    wrapped
}

/// [CBEA p:221 s:15.6] the MFC's local-store accesses take the SPU Local Storage Limit Register wrap.
#[test]
fn a_put_reaching_past_local_store_wraps_to_its_start() {
    // Neither channel write bounds the combined address and size.
    let lsa = (SPU_LS_SIZE - 16) as u32;
    let mut unit = unit_issuing(TCLASS << 24 | RCLASS << 16 | MFC_PUT);
    let want = mark_the_wrap(&mut unit, 64);
    {
        let s = unit.state_mut();
        s.channels.mfc_lsa = lsa;
        s.channels.mfc_eal = 0x100;
        s.channels.mfc_size = 64;
    }
    let (result, effects) = run_once(&mut unit);

    assert_eq!(result.yield_reason, YieldReason::DmaSubmitted);
    let [Effect::DmaEnqueue {
        request,
        payload: None,
    }] = effects.as_slice()
    else {
        panic!("one put that reads local store: {effects:?}");
    };
    assert!(request.local_store_source());
    let source = request.source();
    assert_eq!(
        unit.state()
            .read_ls_wrapped(source.start().raw() as u32, source.length() as u32),
        want,
        "the source reads the wrapped bytes"
    );
}

#[test]
fn a_putllc_stores_the_local_store_line_containing_its_address() {
    let lsa = (SPU_LS_SIZE - 16) as u32;
    let line = ReservedLine::containing(u64::from(TRANSFER_EAL));
    let mut unit = unit_issuing(MFC_PUTLLC);
    let want: Vec<u8> = (0..128).map(|i| i as u8 ^ 0x5A).collect();
    {
        let s = unit.state_mut();
        s.ls[SPU_LS_SIZE - 128..].copy_from_slice(&want);
        s.channels.mfc_lsa = lsa;
        s.set_reservation(Some(line));
    }
    let (_, effects) = run_once_holding(&mut unit, line);

    assert!(
        matches!(
            effects.as_slice(),
            [Effect::ConditionalStore { bytes, .. }] if bytes.bytes() == want.as_slice()
        ),
        "the line is the last 128 bytes: {effects:?}"
    );
}
