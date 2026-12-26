//! The steps of an SPU behind the area of a physical SPU: the bytes that no
//! source gives, its own MFC commands and the halt of its decrementer.

use crate::fault_codes::{
    FAULT_DECREMENTER_HALTED, FAULT_REFUSED_MFC_CMD, FAULT_UNWRITTEN_LOCAL_STORE,
};
use crate::test_asm::{il, lqa, rdch, stqa, wrch};
use crate::{describe_guest_fault, SpuExecutionUnit};
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_exec::{ExecutionContext, ExecutionStepResult, ExecutionUnit, UnitStatus};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{event::TM, MFC_CMD, MFC_EAL, SPU_RD_DEC, SPU_WR_DEC};
use cellgov_time::{tb_to_ticks, Budget, GuestTicks};

/// `stop 0x2A`.
const STOP: u32 = 0x2A;

/// A unit behind an area whose local store holds `program` at address 0.
fn unit_with(program: &[u32]) -> SpuExecutionUnit {
    let mut unit = SpuExecutionUnit::new(UnitId::new(4));
    unit.enter_spu_area();
    let bytes: Vec<u8> = program.iter().flat_map(|word| word.to_be_bytes()).collect();
    unit.land_local_store(0, &bytes).unwrap();
    unit
}

fn run_at(unit: &mut SpuExecutionUnit, tick: u64) -> ExecutionStepResult {
    let memory = GuestMemory::new(0x1000);
    let ctx = ExecutionContext::new(&memory).with_current_tick(GuestTicks::new(tick));
    unit.run_until_yield(Budget::new(100), &ctx, &mut Vec::new())
}

#[test]
fn a_step_that_needs_what_no_source_gives_stops_by_name() {
    // The program, then the fault class, its detail, the address and the
    // name of the fault.
    let rows = [
        // The program ends, and the next word has no source.
        (
            vec![il(3, 1)],
            FAULT_UNWRITTEN_LOCAL_STORE,
            4,
            Some(4),
            "SPU_UNWRITTEN_LOCAL_STORE (detail=0x0004)",
        ),
        // The program's words share the quadword of the load.
        (
            vec![lqa(3, 0), STOP],
            FAULT_UNWRITTEN_LOCAL_STORE,
            8,
            Some(8),
            "SPU_UNWRITTEN_LOCAL_STORE (detail=0x0008)",
        ),
        (
            vec![
                il(3, 0x1234),
                il(4, 0x5000),
                wrch(MFC_EAL, 4),
                wrch(MFC_CMD, 3),
                STOP,
            ],
            FAULT_REFUSED_MFC_CMD,
            0x1234,
            Some(0x5000),
            "SPU_REFUSED_MFC_CMD (detail=0x1234)",
        ),
        (
            vec![il(3, 0x55), wrch(SPU_WR_DEC, 3), STOP],
            FAULT_DECREMENTER_HALTED,
            0x55,
            None,
            "SPU_DECREMENTER_HALTED (detail=0x0055)",
        ),
    ];
    for (program, class, detail, address, name) in rows {
        let mut unit = unit_with(&program);
        unit.halt_decrementer(true, GuestTicks::ZERO);
        let result = run_at(&mut unit, 0);
        assert_eq!(result.fault, Some(FaultKind::Guest(class | detail)));
        assert_eq!(result.local_diagnostics.faulting_ea, address, "{name}");
        // The runtime reads the refused command from the diagnostics.
        let refused = result.local_diagnostics.mfc_refusal;
        let refused = refused.map(|command| (command.word, Some(command.ea)));
        let expected = (class == FAULT_REFUSED_MFC_CMD).then_some((detail, address));
        assert_eq!(refused, expected, "{name}");
        assert_eq!(describe_guest_fault(class | detail).as_deref(), Some(name));
        assert_eq!(unit.status(), UnitStatus::Faulted, "{name}");
    }
}

/// [CBEA p:227 s:15.10] the decrementer stays halted until MFC_CNTL[Dh] is reset and the SPU writes SPU_WrDec.
#[test]
fn the_halt_stops_the_count_and_only_a_write_after_it_starts_the_count_again() {
    let program = [
        il(3, 1000),
        wrch(SPU_WR_DEC, 3),
        STOP,
        rdch(4, SPU_RD_DEC),
        STOP,
        rdch(5, SPU_RD_DEC),
        wrch(SPU_WR_DEC, 3),
        STOP,
    ];
    let mut unit = unit_with(&program);
    let at = |time_base| tb_to_ticks(time_base, 1);
    run_at(&mut unit, at(100));
    unit.halt_decrementer(true, GuestTicks::new(at(300)));
    for (register, halted, time_base) in [(4, true, 700), (5, false, 900)] {
        unit.halt_decrementer(halted, GuestTicks::new(at(time_base)));
        // The end of the halt alone does not start the count.
        assert!(!unit.state().channels.decrementer.running());
        unit.restart().unwrap();
        run_at(&mut unit, at(time_base));
        assert_eq!(unit.state().reg_word(register), 800, "halt {halted}");
    }
    assert!(unit.state().channels.decrementer.running());
    // The count passes 0 before this halt, so the halt raises Tm.
    unit.state_mut().channels.pending_events = 0;
    unit.halt_decrementer(true, GuestTicks::new(at(5000)));
    let channels = &unit.state().channels;
    assert!(!channels.decrementer.running());
    assert_eq!(channels.pending_events, TM);
}

#[test]
fn a_store_gives_its_bytes_a_source_and_the_runtime_takes_its_range_once() {
    let program = [
        il(3, 7),
        stqa(3, 0x100),
        stqa(3, 0x110),
        lqa(4, 0x100),
        STOP,
    ];
    let mut unit = unit_with(&program);
    let result = run_at(&mut unit, 0);
    assert_eq!((result.fault, unit.state().reg_word(4)), (None, 7));
    assert_eq!(unit.drain_local_store_writes(), [(0x100, 0x20)]);
    assert_eq!(unit.drain_local_store_writes(), []);
    // The bytes keep their source after the runtime took the ranges.
    assert_eq!(unit.state().unwritten_byte(0x100, 0x20), None);
}
