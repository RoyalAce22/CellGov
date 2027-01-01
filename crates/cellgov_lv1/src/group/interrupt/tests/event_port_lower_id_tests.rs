use super::*;
use crate::group::interrupt::object_table::support::{boot_objects_below, boot_space_and_ports};
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::event_port::game_os_port_id;
use cellgov_ps3_abi::lv1::spe::GAME_OS_SPE_CALLS;
use cellgov_time::GuestTicks;

/// The `sc` of the 4.93 kernel's call in the setup of a thread's record
/// [OFW-4.93 lv2_kernel a:0x8000000000007d8c].
const RECORD: u64 = 0x8000_0000_0000_7d8c;

/// The `sc` of the 4.93 kernel's call with a thread's record
/// [OFW-4.93 lv2_kernel a:0x8000000000027d20].
const RECORD_START: u64 = 0x8000_0000_0002_7d20;

const LOWER_FREE: &str =
    "an event receive port call while a lower object id is free, so lv1 would give it that id";

fn record_call(thread: u8) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(1),
        number: CONSTRUCT_EVENT_RECEIVE_PORT,
        inputs: [0; 8],
        pc: RECORD,
        lr: 0,
        thread: Some(thread),
        problem_state: false,
        tick: GuestTicks::ZERO,
        time_base: 0,
    }
}

fn refused(r: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: CONSTRUCT_EVENT_RECEIVE_PORT,
        unit: r.unit,
        pc: r.pc,
        what: unmodelled(what),
    })
}

fn constructed(id: u64) -> HypercallDisposition {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [id]);
    answer.push_change(InterruptChange::PortConstructed(EventReceivePort::new(id)));
    HypercallDisposition::Answered(answer)
}

#[test]
fn thread_1s_record_call_before_thread_0s_is_a_lower_free_refusal() {
    let id = game_os_port_id("4.93", 1, RECORD).expect("thread 1's record call");
    let r = record_call(1);
    assert_eq!(
        construct_port(
            &r,
            Some("4.93"),
            boot_space_and_ports(&EventReceivePortState::default())
        ),
        refused(&r, LOWER_FREE)
    );
    let boot = boot_objects_below(id);
    assert_eq!(
        construct_port(&r, Some("4.93"), boot.table()),
        constructed(id)
    );
}

#[test]
fn a_port_call_whose_lower_id_a_port_or_an_outlet_holds_gets_its_captured_id() {
    let id = game_os_port_id("4.93", 1, RECORD).expect("thread 1's record call");
    let first = game_os_port_id("4.93", 0, RECORD).expect("thread 0's record call");
    let r = record_call(1);
    let mut held = EventReceivePortState::default();
    held.construct(EventReceivePort::new(first));
    assert_eq!(
        construct_port(&r, Some("4.93"), boot_space_and_ports(&held)),
        constructed(id)
    );
    let mut outlet = EventReceivePortState::default();
    outlet.construct_outlet(EventReceivePort::new(first));
    assert_eq!(
        construct_port(&r, Some("4.93"), boot_space_and_ports(&outlet)),
        constructed(id)
    );
}

#[test]
fn a_port_call_while_the_logical_spes_lower_id_is_free_is_a_lower_free_refusal() {
    let mut r = record_call(1);
    r.pc = RECORD_START;
    let id = game_os_port_id("4.93", 1, RECORD_START).expect("thread 1's record start call");
    let spe = GAME_OS_SPE_CALLS[0].calls[0].id;
    assert!(spe < id);
    let boot = boot_objects_below(id);
    assert!(boot.spes.spe(spe).is_some());
    assert_eq!(
        construct_port(&r, Some("4.93"), boot.table()),
        constructed(id)
    );
    assert_eq!(
        construct_port(&r, Some("4.93"), boot_space_and_ports(&boot.ports)),
        refused(&r, LOWER_FREE)
    );
}
