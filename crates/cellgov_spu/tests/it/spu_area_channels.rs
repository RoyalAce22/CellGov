//! The channel stores of another unit reach an SPU that runs behind an
//! area: its events, its waits and its status words.

#![allow(
    clippy::unwrap_used,
    reason = "integration test: a panic on unexpected failure is the right behavior"
)]

use cellgov_core::{Runtime, SpuAreaRefusal};
use cellgov_dma::{DmaDirection, DmaRequest};
use cellgov_effects::Effect;
use cellgov_event::UnitId;
use cellgov_exec::UnitStatus;
use cellgov_ps3_abi::hw::spu::{
    event, MfcTagId, MFC_WR_MSSYNC_REQ, MFC_WR_TAG_UPDATE, SPU_WR_OUT_INTR_MBOX, SPU_WR_OUT_MBOX,
};

use crate::asm::wrch;
use crate::spu_area::{
    commit, doubleword, range, runtime_with, state, word, CHANNEL, COUNT, DATA, PROBLEM,
};
use crate::support::loaded_spu;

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
///
/// The test put the program in the local store before the area opened, so
/// this call stores each byte again as another unit does.
fn run_spu(rt: &mut Runtime, spu: UnitId) {
    let local_store = state(rt, spu).ls.clone();
    let (_, unit) = rt.units_mut().find(|(id, _)| *id == spu).unwrap();
    unit.land_local_store(0, &local_store).unwrap();
    rt.set_unit_status_override(ACCESSOR, UnitStatus::Blocked);
    rt.restart_unit(spu).unwrap();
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

/// [CBEA p:98 s:8.6.1] [CBEA p:134 s:9.5.2] [CBEA p:143 s:9.10] a write to a channel with the count 0 stalls the SPU.
/// [CBE-Handbook p:447 s:17.1.6] the stall lasts until the channel can take the data.
/// [CBEA p:150 s:9.11.1] [CBEA p:161 s:9.12.6] [CBEA p:162 s:9.12.7] the count that changes from 0 sets the event of its channel.
#[test]
fn a_count_store_that_frees_a_channel_wakes_the_waiting_unit_and_raises_the_event() {
    let cases = [
        (MFC_WR_MSSYNC_REQ, event::MS),
        (SPU_WR_OUT_MBOX, event::LE),
        (SPU_WR_OUT_INTR_MBOX, event::ME),
    ];
    for (channel, raised) in cases {
        // A new SPU has Le pending. The store of the pending events clears it.
        // The get is outstanding while the SPU waits on the second write.
        let effects = vec![
            select(0),
            doubleword(DATA, 0),
            select(channel),
            get_of(UnitId::new(1)),
            doubleword(COUNT, 1),
        ];
        let program = [wrch(channel, 3), wrch(channel, 3), 0];
        let (mut rt, spu) = runtime_with(effects, |id| {
            let mut unit = loaded_spu(id, &program, &[]);
            unit.state_mut().channels.out_intr_mbox_connected = true;
            unit
        });
        commit(&mut rt, 4);
        run_spu(&mut rt, spu);
        let mut store = rt.step().unwrap();
        let seen = |rt: &Runtime| {
            let pending = state(rt, spu).channels.pending_events;
            (rt.registry().effective_status(spu), pending)
        };
        let blocked = (Some(UnitStatus::Blocked), 0);
        assert_eq!(seen(&rt), blocked, "{channel}: before");
        assert_eq!(rt.refused_spu_area_access(&store), None, "{channel}");
        rt.commit_step(&mut store).unwrap();
        let runnable = (Some(UnitStatus::Runnable), raised);
        assert_eq!(seen(&rt), runnable, "{channel}: after");
    }
}

/// [CBEA p:146 s:9.11] [CBEA p:147 s:9.11.1] the sources disagree on an enabled event that was pending before.
#[test]
fn a_freed_mailbox_leaves_no_source_for_the_count_of_its_enabled_event() {
    // A new unit has Le pending, and no source says whether Me is pending
    // before the first store of the pending events.
    let cases = [
        (SPU_WR_OUT_MBOX, event::LE),
        (SPU_WR_OUT_INTR_MBOX, event::ME),
    ];
    for (channel, raised) in cases {
        let effects = vec![
            select(1),
            doubleword(DATA, u64::from(raised)),
            select(channel),
            doubleword(COUNT, 1),
            select(0),
            load(COUNT),
        ];
        let (mut rt, spu) = runtime_with(effects, |id| {
            let mut unit = loaded_spu(id, &[wrch(channel, 3), wrch(channel, 3), 0], &[]);
            unit.state_mut().channels.out_intr_mbox_connected = true;
            unit
        });
        commit(&mut rt, 3);
        run_spu(&mut rt, spu);
        commit(&mut rt, 1);
        // The freed SPU is runnable again, and only the loads are left.
        rt.set_unit_status_override(spu, UnitStatus::Blocked);
        commit(&mut rt, 1);
        let step = rt.step().unwrap();
        let refused = rt.refused_spu_area_access(&step).map(|r| r.refusal);
        assert_eq!(
            refused,
            Some(SpuAreaRefusal::UnknownBits(u64::MAX)),
            "{channel}"
        );
    }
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
