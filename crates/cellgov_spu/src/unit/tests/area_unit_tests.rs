//! The steps of an SPU behind the area of a physical SPU: the bytes and
//! channel words that no source gives, its own MFC commands and the halt of
//! its decrementer.

use crate::fault_codes::{
    FAULT_DECREMENTER_HALTED, FAULT_REFUSED_MFC_CMD, FAULT_UNSOURCED_CHANNEL,
    FAULT_UNWRITTEN_LOCAL_STORE,
};
use crate::test_asm::{il, lqa, rchcnt, rdch, rr_named, stqa, wrch};
use crate::{describe_guest_fault, SpuExecutionUnit};
use cellgov_effects::FaultKind;
use cellgov_event::UnitId;
use cellgov_exec::{
    ChannelPort, ExecutionContext, ExecutionStepResult, ExecutionUnit, SignalNotifier, UnitStatus,
};
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::event::{S1, SN, TM};
use cellgov_ps3_abi::hw::spu::{
    MFC_CMD, MFC_EAL, MFC_RD_ATOMIC_STAT, MFC_RD_LIST_STALL_STAT, SPU_RD_DEC, SPU_RD_EVENT_STAT,
    SPU_WR_DEC, SPU_WR_EVENT_ACK, SPU_WR_EVENT_MASK,
};
use cellgov_time::{tb_to_ticks, Budget, GuestTicks};

const NOP: u32 = 0x4020_0000;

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

/// [CBEA p:101 s:8.7] a signal in OR mode keeps the bits that the register held.
/// [CBEA p:139 s:9.7.1] a write to SPU_WrDec that changes the most significant bit from 0 to 1 sets Tm at once.
/// [CBEA p:147 s:9.11.1] a rchcnt, a bisled and an interrupt each depend on the count of SPU_RdEventStat.
#[test]
fn an_instruction_that_depends_on_a_channel_word_with_no_source_stops_by_name() {
    use ChannelPort::{Count, Data};
    type Setup = fn(&mut SpuExecutionUnit);
    let none: Setup = |_| {};
    let signal_or: Setup = |unit| {
        unit.set_signal_logical_or(SignalNotifier::One, true)
            .unwrap();
        unit.write_signal(SignalNotifier::One, 1).unwrap();
    };
    let interrupts: Setup = |unit| unit.state_mut().set_interrupts_enabled(true);
    // $3 = all ones and $4 = S1 | Tm.
    let set = [il(3, 0xFFFF), il(4, S1 | TM)];
    let (acknowledge, enable) = (wrch(SPU_WR_EVENT_ACK, 3), wrch(SPU_WR_EVENT_MASK, 4));
    let event_count = rchcnt(5, SPU_RD_EVENT_STAT);
    let event_stat = Some(Count(SPU_RD_EVENT_STAT));
    // The instructions after `set`, and the port of the stop.
    let rows: [(&str, Setup, Vec<u32>, Option<ChannelPort>); 25] = [
        ("first count", none, vec![rdch(5, 8)], Some(Data(8))),
        ("a count", none, vec![wrch(7, 4), rdch(5, 8)], None),
        ("rchcnt", none, vec![rchcnt(5, 9)], Some(Count(9))),
        ("a stored count", none, vec![rchcnt(5, 21)], None),
        ("wrch", none, vec![wrch(9, 3)], Some(Count(9))),
        ("rdch", none, vec![rdch(5, 27)], Some(Count(27))),
        // A read that takes the entry of a channel gives the count that it
        // leaves.
        (
            "the count after a list stall status read",
            |unit| {
                let channels = &mut unit.state_mut().channels;
                channels.list_stall_status = 1;
                // The events saw this stall, so the step entry finds no rise.
                channels.event_levels |= SN;
            },
            vec![
                rdch(5, MFC_RD_LIST_STALL_STAT),
                rchcnt(5, MFC_RD_LIST_STALL_STAT),
            ],
            None,
        ),
        (
            "the count after an atomic status read",
            |unit| unit.state_mut().channels.atomic_status_ready = true,
            vec![rdch(5, MFC_RD_ATOMIC_STAT), rchcnt(5, MFC_RD_ATOMIC_STAT)],
            None,
        ),
        (
            "the count after an event status read",
            |unit| {
                // The write of the mask leaves the count with no source. The
                // events then set the count.
                unit.state_mut().write_event_mask(S1 | TM);
                unit.state_mut().raise_events(S1 | TM);
            },
            vec![rdch(5, SPU_RD_EVENT_STAT), rchcnt(5, SPU_RD_EVENT_STAT)],
            None,
        ),
        (
            "signal in OR mode",
            signal_or,
            vec![rdch(5, 3)],
            Some(Data(3)),
        ),
        ("its count", signal_or, vec![rchcnt(5, 3)], None),
        (
            "signal in overwrite mode",
            |unit| unit.write_signal(SignalNotifier::Two, 1).unwrap(),
            vec![rdch(5, 4)],
            None,
        ),
        (
            "enabled events",
            none,
            vec![enable, event_count],
            event_stat,
        ),
        (
            "acknowledged events",
            none,
            vec![acknowledge, enable, event_count],
            None,
        ),
        (
            "bisled",
            none,
            vec![enable, rr_named("bisled", 6, 5, 0)],
            event_stat,
        ),
        // The Tm of the crossing gives the count. The target of the branch is
        // the stop, at word 67.
        (
            "a bisled after a zero crossing in its step",
            none,
            [
                &[enable, il(8, 0), il(5, 67 * 4), wrch(SPU_WR_DEC, 8)][..],
                &[NOP; 60],
                &[rr_named("bisled", 6, 5, 0)],
            ]
            .concat(),
            None,
        ),
        ("an interrupt", interrupts, vec![enable, NOP], event_stat),
        ("no interrupt", interrupts, vec![NOP], None),
        ("interrupts disabled", none, vec![enable, NOP], None),
        (
            "a first count above 0",
            none,
            vec![acknowledge, enable, wrch(7, 4), event_count],
            None,
        ),
        (
            "a first count below 0",
            none,
            vec![acknowledge, enable, wrch(7, 3), event_count],
            event_stat,
        ),
        (
            "a second count below 0",
            none,
            vec![acknowledge, enable, wrch(7, 4), wrch(7, 3), event_count],
            None,
        ),
        // The status read takes the count of the edge's Tm to 0, and the
        // last write goes from below 0 to below 0, so it makes no edge.
        (
            "a later count below 0 over one below 0",
            none,
            vec![
                acknowledge,
                enable,
                wrch(7, 4),
                wrch(7, 3),
                rdch(5, SPU_RD_EVENT_STAT),
                acknowledge,
                wrch(7, 3),
                event_count,
            ],
            None,
        ),
        // Each enabled event has a source, and other events have none.
        (
            "a status with every enabled event given",
            |unit| unit.state_mut().raise_events(S1 | TM),
            vec![enable, rdch(5, SPU_RD_EVENT_STAT)],
            None,
        ),
        // The event that the read returns has a source, and Tm has none.
        (
            "a status with an open event",
            |unit| unit.state_mut().raise_events(S1),
            vec![enable, rdch(5, SPU_RD_EVENT_STAT)],
            Some(Data(SPU_RD_EVENT_STAT)),
        ),
    ];
    for (name, setup, after, port) in rows {
        let program = [&set[..], &after, &[STOP]].concat();
        let mut unit = unit_with(&program);
        setup(&mut unit);
        let result = run_at(&mut unit, 0);
        let detail = port.map(|port| match port {
            Count(channel) => u32::from(channel),
            Data(channel) => 0x100 | u32::from(channel),
        });
        let fault = detail.map(|detail| FaultKind::Guest(FAULT_UNSOURCED_CHANNEL | detail));
        assert_eq!(result.fault, fault, "{name}");
        if let Some(detail) = detail {
            let named = describe_guest_fault(FAULT_UNSOURCED_CHANNEL | detail);
            let expected = format!("SPU_UNSOURCED_CHANNEL (detail=0x{detail:04x})");
            assert_eq!(named, Some(expected), "{name}");
        }
        let ended = port.map_or(UnitStatus::Finished, |_| UnitStatus::Faulted);
        assert_eq!(unit.status(), ended, "{name}");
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
