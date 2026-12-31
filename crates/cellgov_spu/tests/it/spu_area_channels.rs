//! The channel stores of another unit reach an SPU that runs behind an
//! area: its events, its waits and its status words.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::{Runtime, SpuAreaRefusal};
use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::{Effect, FaultKind};
use cellgov_event::UnitId;
use cellgov_exec::{ChannelPort, UnitStatus};
use cellgov_ps3_abi::hw::spu::{
    event, MfcTagId, MFC_TAG_UPDATE_ANY, MFC_WR_MSSYNC_REQ, MFC_WR_TAG_MASK, MFC_WR_TAG_UPDATE,
    SPU_RD_DEC, SPU_RD_EVENT_STAT, SPU_WR_DEC, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};
use cellgov_ps3_abi::hw::spu_area::{MFC_CNTL_DH, MFC_CNTL_OFFSET, SPU_CHNL_INDEX_OFFSET};
use cellgov_sync::ReservedLine;
use cellgov_time::Budget;

use crate::asm::{rdch, wrch};
use crate::spu_area::{
    add_accessor, commit, doubleword, open, range, runtime_with, runtime_without_area, state, word,
    CHANNEL, COUNT, DATA, OUT_INTR_MBOX, OUT_MBOX, PROBLEM,
};
use crate::support::loaded_spu;

/// The value that starts the SPU through `SPU_RunCntl`.
const RUN_REQUEST: u32 = 1;

/// The address of a lock line in main storage.
const LINE: u64 = 0x200;

/// The unit that emits the stores and the loads.
const ACCESSOR: UnitId = UnitId::new(0);

fn message() -> Effect {
    word(PROBLEM + 0x400C, 0x77)
}

fn signal(register: u64) -> Effect {
    word(PROBLEM + 0x1_400C + 0x8000 * (register - 1), 0x40)
}

fn select(channel: u8) -> Effect {
    doubleword(CHANNEL, u64::from(channel))
}

fn load(at: u64) -> Effect {
    Effect::SharedReadIntent {
        range: range(at, 8),
        source: ACCESSOR,
    }
}

/// The load of the mailbox register that `channel` of the SPU fills.
fn load_message(channel: u8) -> Effect {
    let (at, len) = match channel {
        SPU_WR_OUT_MBOX => (OUT_MBOX, 4),
        _ => (OUT_INTR_MBOX, 8),
    };
    Effect::SharedReadIntent {
        range: range(at, len),
        source: ACCESSOR,
    }
}

/// The stores that give the count of `MFC_WrMSSyncReq` and the pending
/// events. lv1's reset gives neither. The last store ends each event, and
/// leaves channel 0 selected.
fn sourced_events() -> Vec<Effect> {
    vec![
        select(MFC_WR_MSSYNC_REQ),
        doubleword(COUNT, 1),
        select(0),
        doubleword(DATA, 0),
    ]
}

/// Queues a get of 16 bytes for the MFC of `spu`.
fn get_of(spu: UnitId) -> Effect {
    let (source, into) = (range(0x100, 16), range(0x800, 16));
    let request = DmaRequest::new(DmaDirection::Get, source, into, spu).unwrap();
    Effect::DmaEnqueue {
        request: request.with_tag_id(MfcTagId::new(1).unwrap()),
        payload: None,
    }
}

/// Starts the stopped `spu` and steps it alone until it cannot run.
fn run_spu(rt: &mut Runtime, spu: UnitId) {
    give_program(rt, spu);
    rt.restart_unit(spu).unwrap();
    step_alone(rt, spu);
}

/// A runtime whose unit 0 emits `effects`. The SPU with `program` holds the
/// reservation of [`LINE`] when its area opens, and its event mask is Lr.
fn runtime_with_reservation(mut effects: Vec<Effect>, program: &[u32]) -> (Runtime, UnitId) {
    let acquire = Effect::ReservationAcquire {
        line_addr: LINE,
        source: UnitId::new(1),
    };
    effects.insert(0, acquire);
    let (mut rt, spu) = runtime_without_area(effects, |id| {
        let mut unit = loaded_spu(id, program, &[]);
        let state = unit.state_mut();
        state.set_reservation(Some(ReservedLine::containing(LINE)));
        state.channels.event_mask = event::LR;
        unit
    });
    commit(&mut rt, 1);
    open(&mut rt, spu);
    give_program(&mut rt, spu);
    (rt, spu)
}

/// Stores each byte of the local store of `spu` again, as another unit does.
/// The test put the program there before the area opened.
fn give_program(rt: &mut Runtime, spu: UnitId) {
    let local_store = state(rt, spu).ls.clone();
    let (_, unit) = rt.units_mut().find(|(id, _)| *id == spu).unwrap();
    unit.land_local_store(0, &local_store).unwrap();
}

/// Steps the started `spu` alone until it cannot run.
fn step_alone(rt: &mut Runtime, spu: UnitId) {
    rt.set_unit_status_override(ACCESSOR, UnitStatus::Blocked);
    for _ in 0..50 {
        if rt.registry().effective_status(spu) != Some(UnitStatus::Runnable) {
            rt.clear_unit_status_override(ACCESSOR);
            return;
        }
        let mut step = rt.step().unwrap();
        rt.commit_step(&mut step).unwrap();
    }
    panic!("the SPU still runs");
}

/// [CBEA p:160 s:9.12.4] [CBEA p:162 s:9.12.7] [CBEA p:164 s:9.12.9] a store of 0 to an event's bit of the pending event register clears the event.
/// [CBEA p:150 s:9.11.1] a count that changes from 0 sets the event.
#[test]
fn a_store_of_the_pending_events_ends_each_event_until_its_count_rises_again() {
    // The stores after the store of the pending events, and the pending
    // events after the SPU ran. The outbound mailbox is empty throughout.
    let cases = [
        ("no store", vec![], 0),
        ("a second message", vec![message()], 0),
        ("a second signal 1", vec![signal(1)], 0),
        ("a first signal 2", vec![signal(2)], event::S2),
        (
            "a message to an emptied mailbox",
            vec![select(29), doubleword(COUNT, 0), message()],
            event::MB,
        ),
        (
            "a signal 1 to an emptied channel",
            vec![select(3), doubleword(COUNT, 0), signal(1)],
            event::S1,
        ),
    ];
    for (name, after, pending) in cases {
        let mut effects = vec![message(), signal(1), select(0), doubleword(DATA, 0)];
        effects.extend(after);
        let count = effects.len();
        // A local store of zeros holds a stop instruction at 0.
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &[], &[]));
        commit(&mut rt, count);
        run_spu(&mut rt, spu);
        assert_eq!(state(&rt, spu).channels.pending_events, pending, "{name}");
    }
}

/// [CBEA p:150 s:9.11.1] a count that changes from 0 sets the event of its channel, and so does a decrementer whose most significant bit changes from 0 to 1.
/// [CBEA p:148 s:9.11.1] a reservation that another processor resets sets Lr.
/// [CBEA p:161 s:9.12.5] [CBEA p:165 s:9.12.10] [CBEA p:167 s:9.12.12] a store of 0 to an event's bit of the pending event register clears the event.
#[test]
fn an_event_after_the_last_step_of_the_spu_shows_in_a_load_and_ends_at_a_store() {
    let spu_id = UnitId::new(1);
    // The filler steps outlast the get and the count of the decrementer.
    let wait = || vec![word(0x40, 0); 60];
    // The event by name, the effects before the SPU runs, its program, and
    // the effects between its last step and the load.
    let cases = [
        ("Lr", event::LR, vec![], 0, vec![word(LINE, 1)]),
        (
            "Ms",
            event::MS,
            vec![get_of(spu_id)],
            wrch(MFC_WR_MSSYNC_REQ, 3),
            wait(),
        ),
        ("Tm", event::TM, vec![], wrch(SPU_WR_DEC, 3), wait()),
    ];
    for (name, raised, before, instruction, between) in cases {
        let mut effects = sourced_events();
        effects.extend(before);
        effects.push(word(PROBLEM + 0x401C, RUN_REQUEST));
        let before = effects.len();
        let between_count = between.len();
        effects.extend(between);
        effects.extend([load(DATA), doubleword(DATA, 0)]);
        let (mut rt, spu) = runtime_with_reservation(effects, &[instruction, 0]);
        commit(&mut rt, before);
        step_alone(&mut rt, spu);
        let pending = |rt: &Runtime| state(rt, spu).channels.pending_events & raised;
        assert_eq!(pending(&rt), 0, "{name}: the SPU's last step");
        commit(&mut rt, between_count + 1);
        let shown = rt.memory().read(range(DATA, 8)).unwrap().to_vec();
        let shown = u64::from_be_bytes(shown.try_into().unwrap());
        assert_eq!(shown as u32 & raised, raised, "{name}: the load");
        commit(&mut rt, 1);
        run_spu(&mut rt, spu);
        assert_eq!(pending(&rt), 0, "{name}: after the store");
    }
}

/// [CBEA p:148 s:9.11.1] a reservation that another processor resets sets Lr.
/// [CBEA p:147 s:9.11.1] a read of SPU_RdEventStat with the count 0 stalls, and an enabled event sets the count to 1.
/// [CBEA p:237 s:16.3.2] a store of the pending events does not change the count of SPU_RdEventStat.
#[test]
fn a_store_to_the_area_follows_the_reservation_that_its_own_step_lost() {
    // The store after the loss in one step, and the Lr that stays pending.
    // The SPU that waited for the event runs on in each case.
    let cases = [
        ("a store of the index", select(0), event::LR),
        ("a store of the pending events", doubleword(DATA, 0), 0),
    ];
    for (name, store, pending) in cases {
        let run = word(PROBLEM + 0x401C, RUN_REQUEST);
        let effects = vec![select(0), run, word(LINE, 1), store];
        let program = [rdch(2, SPU_RD_EVENT_STAT), 0];
        let (mut rt, spu) = runtime_with_reservation(effects, &program);
        let seen = |rt: &Runtime| {
            let lost = state(rt, spu).channels.pending_events & event::LR;
            (rt.registry().effective_status(spu).unwrap(), lost)
        };
        commit(&mut rt, 2);
        step_alone(&mut rt, spu);
        assert_eq!(seen(&rt), (UnitStatus::Blocked, 0), "{name}: before");
        rt.set_budget(Budget::new(2));
        commit(&mut rt, 1);
        step_alone(&mut rt, spu);
        assert_eq!(seen(&rt), (UnitStatus::Finished, pending), "{name}");
        assert_eq!(state(&rt, spu).reg_word(2), pending, "{name}: the read");
    }
}

/// [CBEA p:139 s:9.7] a decrementer event occurs when the most significant bit changes from 0 to 1.
#[test]
fn a_store_to_the_area_raises_no_tm_that_the_running_spu_did_not_reach() {
    const NOP: u32 = 0x4020_0000;
    // The count of 0 passes 0 inside the storing step, ahead of the SPU's
    // clock. Each row: what the SPU runs next, and the Tm at its stop.
    let rows = [
        ("a new count", vec![wrch(SPU_WR_DEC, 4)], 0),
        ("no new count", vec![NOP; 60], event::TM),
    ];
    for (name, next, pending) in rows {
        let run = word(PROBLEM + 0x401C, RUN_REQUEST);
        let mut effects = vec![select(0), doubleword(DATA, 0), run];
        let before = effects.len();
        effects.extend(vec![word(0x40, 0); 60]);
        effects.push(signal(1));
        let program = [vec![wrch(SPU_WR_DEC, 3)], next, vec![0]].concat();
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &[(4, 1 << 30)]));
        give_program(&mut rt, spu);
        commit(&mut rt, before);
        rt.set_unit_status_override(ACCESSOR, UnitStatus::Blocked);
        commit(&mut rt, 1);
        rt.clear_unit_status_override(ACCESSOR);
        assert!(state(&rt, spu).channels.decrementer.running(), "{name}");
        rt.set_budget(Budget::new(61));
        commit(&mut rt, 1);
        let seen = |rt: &Runtime, raised| state(rt, spu).channels.pending_events & raised;
        assert_eq!(seen(&rt, event::S1), event::S1, "{name}: the store");
        assert_eq!(seen(&rt, event::TM), 0, "{name}: after the store");
        rt.set_budget(Budget::new(1));
        for _ in 0..70 {
            if rt.registry().effective_status(spu) != Some(UnitStatus::Runnable) {
                break;
            }
            commit(&mut rt, 1);
        }
        assert_eq!(seen(&rt, event::TM), pending, "{name}: at the stop");
    }
}

/// [CBEA p:150 s:9.11.1] a decrementer whose most significant bit changes from 0 to 1 sets Tm.
#[test]
fn a_store_to_the_area_keeps_the_tm_that_a_waiting_spu_did_not_reach() {
    let run = word(PROBLEM + 0x401C, RUN_REQUEST);
    let mut effects = vec![select(0), doubleword(DATA, 0), run];
    let before = effects.len();
    effects.extend(vec![word(0x40, 0); 60]);
    effects.push(doubleword(DATA, 0));
    let program = [wrch(SPU_WR_DEC, 3), rdch(2, SPU_RD_EVENT_STAT), 0];
    let (mut rt, spu) = runtime_with(effects, |id| {
        let mut unit = loaded_spu(id, &program, &[]);
        unit.state_mut().channels.event_mask = event::TM;
        unit
    });
    give_program(&mut rt, spu);
    commit(&mut rt, before);
    step_alone(&mut rt, spu);
    let status = |rt: &Runtime| rt.registry().effective_status(spu);
    assert_eq!(status(&rt), Some(UnitStatus::Blocked), "the wait");
    // The clock of the other unit is below the zero crossing at the store.
    let other = add_accessor(&mut rt, vec![word(0x80, 0); 60]);
    rt.set_budget(Budget::new(61));
    let mut store = rt.step().unwrap();
    assert_eq!((store.unit, store.effects.len()), (ACCESSOR, 61));
    rt.commit_step(&mut store).unwrap();
    assert_eq!(
        rt.registry().effective_status(other),
        Some(UnitStatus::Runnable)
    );
    rt.set_budget(Budget::new(1));
    for _ in 0..70 {
        if status(&rt) == Some(UnitStatus::Finished) {
            break;
        }
        commit(&mut rt, 1);
    }
    assert_eq!(state(&rt, spu).reg_word(2), event::TM);
}

/// [CBEA p:139 s:9.7] a decrementer event occurs when the most significant bit changes from 0 to 1.
#[test]
fn a_store_behind_the_running_spu_keeps_the_tm_of_a_later_crossing() {
    const NOP: u32 = 0x4020_0000;
    let run = word(PROBLEM + 0x401C, RUN_REQUEST);
    let effects = vec![select(0), run, word(0x40, 0), doubleword(DATA, 0)];
    let program = [
        vec![wrch(SPU_WR_DEC, 3)],
        vec![NOP; 2_000],
        vec![rdch(2, SPU_RD_EVENT_STAT), 0],
    ]
    .concat();
    let (mut rt, spu) = runtime_with(effects, |id| {
        let mut unit = loaded_spu(id, &program, &[(3, 10)]);
        unit.state_mut().channels.event_mask = event::TM;
        unit
    });
    give_program(&mut rt, spu);
    commit(&mut rt, 3);
    // The count of 10 passes 0 at 440 ticks, inside the step of the SPU.
    rt.set_budget(Budget::new(600));
    let mut ahead = rt.step().unwrap();
    assert_eq!(ahead.unit, spu, "the SPU runs ahead");
    rt.commit_step(&mut ahead).unwrap();
    rt.set_budget(Budget::new(1));
    let mut store = rt.step().unwrap();
    assert_eq!(store.unit, ACCESSOR);
    rt.commit_step(&mut store).unwrap();
    rt.set_budget(Budget::new(1_000));
    step_alone(&mut rt, spu);
    assert_eq!(state(&rt, spu).reg_word(2), event::TM);
}

/// [CBEA p:139 s:9.7] a write to SPU_WrDec starts the decrementer, and MFC_CNTL[Dh] stops it.
/// [CBEA p:227 s:15.10] the halted decrementer stays halted until Dh is reset and the SPU writes SPU_WrDec.
#[test]
fn a_halt_behind_the_running_spu_does_not_raise_the_count_that_it_read() {
    const NOP: u32 = 0x4020_0000;
    let run = word(PROBLEM + 0x401C, RUN_REQUEST);
    let halt = doubleword(
        CHANNEL - SPU_CHNL_INDEX_OFFSET + MFC_CNTL_OFFSET,
        MFC_CNTL_DH,
    );
    let effects = vec![run, word(0x40, 0), halt];
    let program = [
        vec![wrch(SPU_WR_DEC, 3)],
        vec![NOP; 200],
        vec![rdch(2, SPU_RD_DEC)],
        vec![NOP; 2_000],
        vec![rdch(5, SPU_RD_DEC), 0],
    ]
    .concat();
    let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &[(3, 1_000)]));
    give_program(&mut rt, spu);
    commit(&mut rt, 2);
    rt.set_budget(Budget::new(1_000));
    let mut ahead = rt.step().unwrap();
    assert_eq!(ahead.unit, spu, "the SPU runs ahead");
    rt.commit_step(&mut ahead).unwrap();
    let first = state(&rt, spu).reg_word(2);
    assert!((1..1_000).contains(&first), "{first}");
    rt.set_budget(Budget::new(1));
    let mut halt = rt.step().unwrap();
    assert_eq!(halt.unit, ACCESSOR);
    rt.commit_step(&mut halt).unwrap();
    rt.set_budget(Budget::new(1_000));
    step_alone(&mut rt, spu);
    assert_eq!(state(&rt, spu).reg_word(5), first, "the count stopped");
}

/// [CBEA p:148 s:9.11.1] a request is complete when its transfers are.
/// [CBEA p:167 s:9.12.12] a store of 0 to Ms of the pending event register clears the event.
#[test]
fn a_transfer_that_ends_in_the_storing_step_ends_before_the_store() {
    let run = word(PROBLEM + 0x401C, RUN_REQUEST);
    let mut effects = sourced_events();
    effects.extend([get_of(UnitId::new(1)), run]);
    let before = effects.len();
    // The last step emits a filler for each tick and then the store.
    effects.extend(vec![word(0x40, 0); 60]);
    effects.push(doubleword(DATA, 0));
    let (mut rt, spu) = runtime_with_reservation(effects, &[wrch(MFC_WR_MSSYNC_REQ, 3), 0]);
    commit(&mut rt, before);
    step_alone(&mut rt, spu);
    assert_eq!(rt.dma_queue().len(), 1, "the get is outstanding");
    rt.set_budget(Budget::new(61));
    commit(&mut rt, 1);
    assert!(rt.dma_queue().is_empty(), "the get ended in the step");
    run_spu(&mut rt, spu);
    assert_eq!(state(&rt, spu).channels.pending_events & event::MS, 0);
}

/// [CBEA p:98 s:8.6.1] [CBEA p:134 s:9.5.2] [CBEA p:143 s:9.10] a write to a channel with the count 0 stalls the SPU.
/// [CBE-Handbook p:447 s:17.1.6] the stall lasts until the channel can take the data.
/// [CBEA p:150 s:9.11.1] [CBEA p:161 s:9.12.6] [CBEA p:162 s:9.12.7] the count that changes from 0 sets the event of its channel.
#[test]
fn an_access_that_frees_a_channel_wakes_the_waiting_unit_and_raises_the_event() {
    let count = || doubleword(COUNT, 1);
    let cases = [
        (MFC_WR_MSSYNC_REQ, event::MS, count()),
        (SPU_WR_OUT_MBOX, event::LE, count()),
        (SPU_WR_OUT_MBOX, event::LE, load_message(SPU_WR_OUT_MBOX)),
        (SPU_WR_OUT_INTR_MBOX, event::ME, count()),
        (
            SPU_WR_OUT_INTR_MBOX,
            event::ME,
            load_message(SPU_WR_OUT_INTR_MBOX),
        ),
    ];
    for (channel, raised, access) in cases {
        let name = format!("{channel}, {access:?}");
        // The get is outstanding while the SPU waits on the second write.
        let mut effects = sourced_events();
        effects.extend([select(channel), get_of(UnitId::new(1)), access]);
        let before = effects.len() - 1;
        let program = [wrch(channel, 3), wrch(channel, 3), 0];
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &[]));
        commit(&mut rt, before);
        run_spu(&mut rt, spu);
        let mut freeing = rt.step().unwrap();
        let seen = |rt: &Runtime| {
            let pending = state(rt, spu).channels.pending_events;
            (rt.registry().effective_status(spu), pending)
        };
        let blocked = (Some(UnitStatus::Blocked), 0);
        assert_eq!(seen(&rt), blocked, "{name}: before");
        assert_eq!(rt.refused_spu_area_access(&freeing), None, "{name}");
        rt.commit_step(&mut freeing).unwrap();
        let runnable = (Some(UnitStatus::Runnable), raised);
        assert_eq!(seen(&rt), runnable, "{name}: after");
    }
}

/// [CBEA p:161 s:9.12.6] the event occurs when the count changes from 0 to a nonzero value.
#[test]
fn an_empty_interrupt_mailbox_gives_the_last_taken_message_until_a_store_drops_another() {
    const MESSAGES: [u32; 2] = [0x11, 0x22];
    let free = || doubleword(COUNT, 1);
    let take = || load_message(SPU_WR_OUT_INTR_MBOX);
    let take_other = || load_message(SPU_WR_OUT_MBOX);
    let empty = Err(SpuAreaRefusal::EmptyMailbox);
    let again = Ok((0x22, 0));
    // The channel that the SPU writes twice, the accesses of the accessor
    // with a run of the SPU before each, and the result of one more load:
    // its word and the pending events, or its refusal.
    let cases = [
        (SPU_WR_OUT_MBOX, vec![take_other(), take_other()], empty),
        (SPU_WR_OUT_INTR_MBOX, vec![], Ok((0x11, event::ME))),
        (SPU_WR_OUT_INTR_MBOX, vec![take()], Ok((0x22, event::ME))),
        (SPU_WR_OUT_INTR_MBOX, vec![take(), take()], again),
        (SPU_WR_OUT_INTR_MBOX, vec![take(), take(), take()], again),
        // This store reaches an empty mailbox, so it drops no message.
        (SPU_WR_OUT_INTR_MBOX, vec![take(), take(), free()], again),
        (SPU_WR_OUT_INTR_MBOX, vec![take(), free()], empty),
        (SPU_WR_OUT_INTR_MBOX, vec![free(), free()], empty),
    ];
    for (channel, accesses, expected) in cases {
        let name = format!("{channel}, {accesses:?}");
        let last = load_message(channel);
        let Effect::SharedReadIntent { range: window, .. } = last else {
            panic!("{name}: the last access is a load");
        };
        let mut effects = sourced_events();
        effects.push(select(channel));
        let setup = effects.len();
        let count = accesses.len();
        effects.extend(accesses);
        effects.extend([select(0), doubleword(DATA, 0), last]);
        let program = [wrch(channel, 3), wrch(channel, 4), 0];
        let regs = [(3, MESSAGES[0]), (4, MESSAGES[1])];
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &regs));
        commit(&mut rt, setup);
        run_spu(&mut rt, spu);
        for _ in 0..count {
            commit(&mut rt, 1);
            step_alone(&mut rt, spu);
        }
        commit(&mut rt, 2);
        let mut step = rt.step().unwrap();
        let given = match rt.refused_spu_area_access(&step) {
            Some(refused) => Err(refused.refusal),
            None => {
                let bytes = rt.memory().read(window).unwrap();
                let word = bytes.iter().fold(0, |word, &b| word << 8 | u64::from(b));
                rt.commit_step(&mut step).unwrap();
                Ok((word, state(&rt, spu).channels.pending_events))
            }
        };
        assert_eq!(given, expected, "{name}");
        // A load that gets the last taken message again breaks no invariant.
        let site = "runtime.spu_area_mailbox_load_refused";
        let breaks = rt.lv2_host().invariant_break_site_count(site);
        assert_eq!(breaks, 0, "{name}");
    }
}

/// The word that the window of `SPU_ChnlCnt` or `SPU_ChnlData` shows at `at`.
fn shown(rt: &Runtime, at: u64) -> u64 {
    let bytes = rt.memory().read(range(at, 8)).unwrap();
    u64::from_be_bytes(bytes[..].try_into().unwrap())
}

/// [CBEA p:147 s:9.11.1] an event whose bit in the mask is 1 sets the count to 1.
#[test]
fn a_load_gives_the_count_after_an_enabled_event_that_was_pending() {
    let mailboxes = [
        (SPU_WR_OUT_MBOX, event::LE),
        (SPU_WR_OUT_INTR_MBOX, event::ME),
    ];
    // The channel that the SPU writes twice, the event, and the access of
    // the accessor after the first two steps of the SPU.
    let mut cases: Vec<_> = mailboxes
        .into_iter()
        .flat_map(|(channel, raised)| {
            [doubleword(COUNT, 1), load_message(channel)].map(|access| (channel, raised, access))
        })
        .collect();
    // Here a step of the SPU raises the event.
    cases.push((MFC_WR_MSSYNC_REQ, event::MS, word(0x40, 0)));
    for (channel, raised, access) in cases {
        let effects = vec![
            select(0),
            doubleword(DATA, u64::from(raised)),
            select(1),
            doubleword(DATA, u64::from(raised)),
            // The first count store of channel 9 possibly raises Ms, so a
            // store of the event count follows it.
            select(channel),
            doubleword(COUNT, 1),
            select(0),
            doubleword(COUNT, 0),
            select(channel),
            access,
            select(0),
            load(COUNT),
        ];
        let program = [wrch(channel, 3), wrch(channel, 3), 0];
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &[]));
        commit(&mut rt, 9);
        run_spu(&mut rt, spu);
        commit(&mut rt, 1);
        // The freed SPU is runnable again, and only the loads are left.
        rt.set_unit_status_override(spu, UnitStatus::Blocked);
        commit(&mut rt, 2);
        assert_eq!(shown(&rt, COUNT), 1, "{channel}");
    }
}

/// [CBEA p:127 s:9.3.5] an update request of the SPU gives the tag status.
/// [CBEA p:128 s:9.3.6] a status bit is 1 for an enabled tag group with no outstanding operation.
/// [CBEA p:135 s:9.5.3] a read takes the oldest message of the inbound mailbox.
#[test]
fn the_data_of_a_status_channel_keeps_its_source_until_the_spu_takes_an_entry() {
    let (enable, request) = (wrch(MFC_WR_TAG_MASK, 4), wrch(MFC_WR_TAG_UPDATE, 3));
    let request_any = wrch(MFC_WR_TAG_UPDATE, 4);
    let nothing = 0x4020_0000;
    let unknown = Err(SpuAreaRefusal::UnknownBits(u64::MAX));
    // The channel, the messages for the mailbox, the program without its
    // stop, and the data that a load gives after it.
    let cases = [
        (24, vec![], vec![nothing], Ok(0)),
        (24, vec![], vec![enable, request], Ok(1)),
        (24, vec![], vec![enable, request, rdch(5, 24)], unknown),
        // The second request drops the unread status. With no enabled group,
        // it gives no status of its own.
        (24, vec![], vec![request, request_any], unknown),
        (29, vec![], vec![nothing], Ok(0)),
        (29, vec![0x77], vec![rdch(5, 29)], unknown),
        // The read takes one message, and the other one stays.
        (29, vec![0x77, 0x78], vec![rdch(5, 29)], Ok(0x78)),
    ];
    // $3 requests an immediate update. $4 enables tag group 0, and requests
    // an update when any enabled group completes.
    let regs = [(3, 0), (4, MFC_TAG_UPDATE_ANY)];
    for (row, (channel, sent, mut program, expected)) in cases.into_iter().enumerate() {
        program.push(0);
        let mut effects = vec![select(channel), doubleword(DATA, 0)];
        effects.extend(sent.into_iter().map(|sent| word(PROBLEM + 0x400C, sent)));
        let before = effects.len();
        effects.extend([select(channel), load(DATA)]);
        let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &regs));
        commit(&mut rt, before);
        run_spu(&mut rt, spu);
        commit(&mut rt, 1);
        let step = rt.step().unwrap();
        let seen = match rt.refused_spu_area_access(&step) {
            Some(refused) => Err(refused.refusal),
            None => Ok(shown(&rt, DATA)),
        };
        assert_eq!(seen, expected, "row {row}");
    }
}

/// [CBEA p:143 s:9.10] [CBEA p:150 s:9.11.1] the count of MFC_WrMSSyncReq that changes from 0 sets Ms, and no source gives the count before its first store.
#[test]
fn a_store_that_possibly_raises_an_event_stops_the_spu_that_waits_for_it() {
    let run = word(PROBLEM + 0x401C, RUN_REQUEST);
    let effects = vec![
        select(0),
        doubleword(DATA, 0),
        select(1),
        doubleword(DATA, u64::from(event::MS)),
        run,
        select(MFC_WR_MSSYNC_REQ),
        doubleword(COUNT, 1),
    ];
    let program = [rdch(2, SPU_RD_EVENT_STAT), 0];
    let (mut rt, spu) = runtime_with(effects, |id| loaded_spu(id, &program, &[]));
    give_program(&mut rt, spu);
    let status = |rt: &Runtime| rt.registry().effective_status(spu);
    commit(&mut rt, 5);
    step_alone(&mut rt, spu);
    assert_eq!(status(&rt), Some(UnitStatus::Blocked), "the wait");
    commit(&mut rt, 2);
    let fault = (0..50).find_map(|_| {
        let mut step = rt.step().ok()?;
        let fault = step.result.fault;
        rt.commit_step(&mut step).unwrap();
        fault
    });
    let Some(FaultKind::Guest(code)) = fault else {
        panic!("the SPU does not stop: {fault:?}");
    };
    // The detail is the count of channel 0, the event status.
    assert_eq!(
        cellgov_spu::describe_guest_fault(code).as_deref(),
        Some("SPU_UNSOURCED_CHANNEL (detail=0x0000)")
    );
    assert_eq!(status(&rt), Some(UnitStatus::Faulted));
}

#[test]
fn each_mark_of_a_channel_word_moves_the_state_hash() {
    let (mut rt, spu) = runtime_with(vec![], |id| loaded_spu(id, &[], &[]));
    let mut hashes = vec![rt.sync_state_hash()];
    let ports = [
        ChannelPort::Count(3),
        ChannelPort::Data(1),
        ChannelPort::Data(0),
    ];
    for port in ports {
        let (_, unit) = rt.units_mut().find(|(id, _)| *id == spu).unwrap();
        let gave = !unit.unsourced_channels().contains(port);
        unit.mark_channel_port(port, !gave);
        hashes.push(rt.sync_state_hash());
    }
    let count = hashes.len();
    hashes.sort_unstable();
    hashes.dedup();
    assert_eq!(hashes.len(), count);
}

/// [CBEA p:238 s:16.3.3] a count store changes only the count, so the word that it leaves in the channel is not 0.
#[test]
fn a_count_store_that_drops_a_status_word_leaves_the_data_with_no_source() {
    // The channel, the stores before the SPU runs, and its status word.
    let cases = [
        (24, vec![doubleword(COUNT, 0), doubleword(DATA, 0)], 0x53),
        (25, vec![], 0x54),
    ];
    for (channel, before, status) in cases {
        let mut effects = vec![select(channel)];
        effects.extend(before);
        let count = effects.len();
        // The store of the index shows the word that the SPU's run left.
        effects.extend([
            select(channel),
            load(DATA),
            doubleword(COUNT, 0),
            load(DATA),
        ]);
        // The program asks for the tag status at once.
        let (mut rt, spu) = runtime_with(effects, |id| {
            let mut unit = loaded_spu(id, &[wrch(MFC_WR_TAG_UPDATE, 3), 0], &[]);
            unit.state_mut().channels.tag_mask = 0x53;
            unit.state_mut().channels.list_stall_status = 0x54;
            unit
        });
        commit(&mut rt, count);
        run_spu(&mut rt, spu);
        commit(&mut rt, 2);
        let held = rt.memory().read(range(DATA, 8)).unwrap().to_vec();
        assert_eq!(held, u64::to_be_bytes(status), "{channel}: before");
        commit(&mut rt, 1);
        let step = rt.step().unwrap();
        let refused = rt.refused_spu_area_access(&step).map(|r| r.refusal);
        assert_eq!(
            refused,
            Some(SpuAreaRefusal::UnknownBits(u64::MAX)),
            "{channel}: after"
        );
    }
}
