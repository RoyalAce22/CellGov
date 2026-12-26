//! The raise of a unit that names no hardware thread.

use super::*;
use crate::group::interrupt::pause::PausedThread;

fn unnamed() -> RaiseOrigin {
    RaiseOrigin {
        caller: Caller::Unnamed,
        unit: UnitId::new(7),
        tick: GuestTicks::new(9),
    }
}

#[test]
fn an_unnamed_caller_on_a_plug_of_a_running_thread_is_a_refusal_that_writes_nothing() {
    let bitmaps = registered(1);
    let ports = EventReceivePortState::default();
    let paused = PausedThreadState::default();
    let storage = storage(0, PLUG_BIT);
    let state = RaiseState {
        bitmaps: &bitmaps,
        ports: &ports,
        paused: &paused,
        storage: &storage,
    };
    let mut answer = HypercallAnswer::lv1_status(0, []);
    assert_eq!(
        raise(unnamed(), &state, key(1), PLUG, &mut answer),
        Err(UnmodelledError::new(
            "an event on a plug of a running thread, from a unit that names no hardware thread"
        ))
    );
    assert_eq!(answer, HypercallAnswer::lv1_status(0, []));
}

#[test]
fn an_unnamed_caller_on_a_plug_of_a_paused_thread_writes_the_status_and_wakes_it() {
    let bitmaps = registered(1);
    let ports = EventReceivePortState::default();
    let mut paused = PausedThreadState::default();
    paused.pause(PausedThread {
        thread: 1,
        decrementer_wakes: false,
        decrementer_expiry: None,
    });
    let storage = storage(0, PLUG_BIT);
    let state = RaiseState {
        bitmaps: &bitmaps,
        ports: &ports,
        paused: &paused,
        storage: &storage,
    };
    let mut answer = HypercallAnswer::lv1_status(0, []);
    assert_eq!(raise(unnamed(), &state, key(1), PLUG, &mut answer), Ok(()));
    let mut expected = HypercallAnswer::lv1_status(0, []);
    expected.effects.push(Effect::SharedWriteIntent {
        range: ByteRange::new(GuestAddr::new(BITMAP), 8).expect("the status doubleword"),
        bytes: WritePayload::new(PLUG_BIT.to_be_bytes().to_vec()),
        source: UnitId::new(7),
        source_time: GuestTicks::new(9),
    });
    expected.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key: key(1),
        index: 0,
        value: PLUG_BIT,
    }));
    expected.push_change(InterruptChange::ThreadWoken(1));
    assert_eq!(answer, expected);
}
