//! Which paths through lv1 cost a thread its reservation.
//!
//! Facts: `topic:lv1.interrupt.reservation_loss`.

use cellgov_event::UnitId;
use cellgov_lv1::{ExternalDelivery, ExternalRaise, ThreadInterrupt};
use cellgov_ps3_abi::lv1::call::GET_LOGICAL_PARTITION_ID;
use cellgov_sync::ReservedLine;

use super::resume::sent_then_masked;
use super::{call, register, runtime, Runtime, PLUG_BIT, RAISED_MSR, SEND_SC, VECTOR};

/// A number past the end of lv1's hypercall table.
const PAST_THE_TABLE: u64 = 256;

/// The reserved line, which no path writes.
const LINE: u64 = 0x1000;

/// A holder that no path reaches.
const BYSTANDER: UnitId = UnitId::new(7);

/// Gives the runtime's one thread a reservation, runs `path`, and returns
/// whether the thread still holds it.
fn held_after(mut rt: Runtime, path: impl FnOnce(&mut Runtime)) -> bool {
    let unit = rt.registry().ids().next().expect("thread 1");
    for holder in [unit, BYSTANDER] {
        let line = ReservedLine::containing(LINE);
        rt.reservations_mut().insert_or_replace(holder, line);
    }
    path(&mut rt);
    assert_eq!(rt.hypervisor().refusal(), None);
    assert!(rt.reservations().is_held_by(BYSTANDER));
    rt.reservations().is_held_by(unit)
}

fn step(rt: &mut Runtime) {
    let mut step = rt.step().expect("a step");
    rt.commit_step(&mut step).expect("commit");
}

/// Whether thread 1 keeps its reservation through its hypercall `number`.
fn held_after_call(number: u64) -> bool {
    let mut rt = runtime(0);
    register(&mut rt, 1, vec![call(SEND_SC, number, &[])], None);
    held_after(rt, step)
}

/// Whether running thread 1 keeps its reservation through an interprocessor
/// interrupt for which lv1's handler raises `external`.
fn held_after_signal(external: Option<ExternalRaise>) -> bool {
    let mut rt = runtime(0);
    register(&mut rt, 1, vec![], None);
    held_after(rt, |rt| {
        rt.interrupt_running_thread(&ThreadInterrupt {
            thread: 1,
            external,
            clears_decrementer: false,
        });
    })
}

/// Whether thread 1 keeps its reservation through a mediated take with
/// `mask` in its mask doubleword.
fn held_after_mediated_take(mask: u64) -> bool {
    let (rt, seen) = sent_then_masked(mask);
    let held = held_after(rt, step);
    assert_eq!(seen.borrow().mediated_takes, 1);
    held
}

#[test]
fn a_thread_keeps_its_reservation_through_lv1_only_on_the_past_the_table_return() {
    let deliver = ExternalRaise::Deliver(ExternalDelivery {
        vector: VECTOR,
        msr: RAISED_MSR,
    });
    let rows = [
        ("past the table", held_after_call(PAST_THE_TABLE), true),
        (
            "signal, mediated",
            held_after_signal(Some(ExternalRaise::Mediated)),
            false,
        ),
        ("signal, no raise", held_after_signal(None), false),
        ("signal, vector", held_after_signal(Some(deliver)), false),
        (
            "table call",
            held_after_call(GET_LOGICAL_PARTITION_ID),
            false,
        ),
        ("take, resumed", held_after_mediated_take(0), false),
        ("take, vector", held_after_mediated_take(PLUG_BIT), false),
    ];
    for (path, held, expected) in rows {
        assert_eq!(held, expected, "{path}");
    }
}
