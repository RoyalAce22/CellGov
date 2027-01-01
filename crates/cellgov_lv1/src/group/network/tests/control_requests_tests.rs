//! The answers of the `net_control` requests other than 1 and 4.

use super::*;
use crate::answer::HypercallRefusal;
use crate::group::device_bus::DeviceBusChange;
use crate::group::network::indicator::NETWORK_DEVICE;
use crate::identity::SYNTHETIC_CONSOLE_IDENTITY;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::call::{CLOSE_DEVICE, OPEN_DEVICE};
use cellgov_ps3_abi::lv1::network::WakeList;
use cellgov_time::GuestTicks;

const ILLEGAL: u64 = 0xFFFF_FFEF;
const UNSUPPORTED: u64 = 0xFFFF_FFF0;
const NO_DATA: u64 = 0xFFFF_FFFA;
const NO_PRIVILEGE: u64 = 0xFFFF_FFFD;
const REQUEST_RANGE: u64 = 0x4_FFFF_FFEF;

const SET_IP_ADDRESS: u64 = 0x8000_0000_0000_0001;
const GET_HARDWARE_VALUE: u64 = 0x8000_0000_0000_0002;

/// Channel words that differ from the synthetic ones.
const OTHER_WORDS: [u64; 2] = [0x07FF_1234_5678_9ABC, 0x55];

/// Request `code` for device 0 of bus 1 with `inputs` in r6 to r8.
fn request(code: u64, inputs: [u64; 3]) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(0),
        number: NET_CONTROL,
        inputs: [1, 0, code, inputs[0], inputs[1], inputs[2], 0, 0],
        pc: 0x8000_0000_000A_25D8,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

fn control_with(
    call: &HypercallRequest,
    identity: &ConsoleIdentity,
    settings: ControlSettings,
) -> HypercallDisposition {
    let mut devices = DeviceBusState::default();
    devices.apply(DeviceBusChange::Opened(NETWORK_DEVICE));
    net_control(
        call,
        Some("4.93"),
        &devices,
        &NetworkState::default(),
        identity,
        settings,
    )
}

fn answered(r3: u64, outputs: [u64; 2]) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, outputs))
}

/// - Request 2: [OFW-4.93 lv1 a:0x244CA4-0x244D90].
/// - Request 3: [OFW-4.93 lv1 a:0x244D94-0x244DA8],
///   [OFW-4.93 lv1 a:0x243BA8-0x243BB8] and
///   [OFW-4.93 lv1 a:0x23FC04-0x23FD3C].
/// - Request 6: [OFW-4.93 lv1 a:0x244B78-0x244BE0].
/// - Requests 7 and 8: [OFW-4.93 lv1 a:0x244BE4-0x244BF8] and
///   [OFW-4.93 lv1 a:0x244FAC-0x244FFC].
/// - Requests 9 to 11: [OFW-4.93 lv1 a:0x24B7A4-0x24B7B0],
///   [OFW-4.93 lv1 a:0x24BD30-0x24BD3C] and
///   [OFW-4.93 lv1 a:0x2484B0-0x2484BC].
/// - The codes with the top bit set: [OFW-4.93 lv1 a:0x245000-0x245048] and
///   [OFW-4.93 lv1 a:0x245084-0x245094].
#[test]
fn each_request_gets_the_answer_of_a_console_with_no_link_and_no_wireless_adapter() {
    let cases = [
        (2, [0, 0, 0], 0),
        (2, [1, 0, 0], 0),
        (2, [2, 0, 0], 0),
        (2, [3, 0, 0], ILLEGAL),
        (2, [1 << 32, 0, 0], ILLEGAL),
        (3, [0, 0x10, 0], ILLEGAL),
        (3, [2, 0, 0], 0),
        (3, [2, 0x10, 0], 0),
        (3, [2, 0x40, 0], ILLEGAL),
        (3, [2, 0x42, 0], 0),
        (6, [0, 0, 0], NO_DATA),
        (6, [4, 0, 0], NO_DATA),
        (7, [0, 0, 0], UNSUPPORTED),
        (7, [4, 0, 0], UNSUPPORTED),
        (8, [0, 0, 0], 0),
        (8, [1, 0, 0], 0xFFFF_FFEC),
        (8, [2, 0, 0], 0),
        (8, [3, 0, 0], ILLEGAL),
        (9, [0, 0, 0], UNSUPPORTED),
        (10, [0, 0, 0], UNSUPPORTED),
        (11, [0, 0, 0], UNSUPPORTED),
        (SET_IP_ADDRESS, [0, 0, 0], ILLEGAL),
        (GET_HARDWARE_VALUE, [0, 0, 0], NO_DATA),
        (GET_HARDWARE_VALUE, [2, 0, 0], ILLEGAL),
    ];
    assert_eq!(cases.len(), 24);
    for (code, inputs, r3) in cases {
        assert_eq!(
            control_with(
                &request(code, inputs),
                &SYNTHETIC_CONSOLE_IDENTITY,
                CONSOLE_SETTINGS
            ),
            answered(r3, [0; 2]),
            "request {code:#x} {inputs:x?}"
        );
    }
}

/// - [OFW-4.93 lv1 a:0x244BAC-0x244BE0] and
///   [OFW-4.93 lv1 a:0x24505C-0x24506C] give the channel words.
/// - [OFW-4.93 lv1 a:0x244FC0-0x244FCC] and
///   [OFW-4.93 lv1 a:0x244F54-0x244F70] fail a request.
/// - [OFW-4.93 lv1 a:0x307F40-0x307F48] fails a code above 11.
/// - [OFW-4.93 lv1 a:0x245038-0x245048] gives the transceiver's identifier.
#[test]
fn a_partition_without_the_privilege_gets_less_from_each_request_that_checks_it() {
    let identity = ConsoleIdentity {
        channel_words: OTHER_WORDS,
        ..SYNTHETIC_CONSOLE_IDENTITY
    };
    let without = ControlSettings {
        privilege_mask: !4,
        ..CONSOLE_SETTINGS
    };
    // The call, then the answer with the privilege and without it.
    let cases = [
        (
            request(6, [0; 3]),
            (0, OTHER_WORDS),
            (0, [0x07FF_0000_0000_0000, 0]),
        ),
        (request(8, [0; 3]), (0, [0; 2]), (NO_PRIVILEGE, [0; 2])),
        (request(5, [2, 0, 0]), (0, [0; 2]), (NO_PRIVILEGE, [0; 2])),
        (request(5, [1, 0, 0]), (0, [0; 2]), (0, [0; 2])),
        (
            request(12, [0; 3]),
            (ILLEGAL, [0; 2]),
            (REQUEST_RANGE, [0; 2]),
        ),
        (
            request(GET_HARDWARE_VALUE, [0; 3]),
            (NO_DATA, [0; 2]),
            (REQUEST_RANGE, [0; 2]),
        ),
        (
            request(GET_HARDWARE_VALUE, [1, 0, 0]),
            (0, [0x0141_0E40, 0]),
            (REQUEST_RANGE, [0; 2]),
        ),
    ];
    assert_eq!(cases.len(), 7);
    for (call, privileged, unprivileged) in cases {
        for (settings, (r3, outputs)) in [(CONSOLE_SETTINGS, privileged), (without, unprivileged)] {
            let mut answer = HypercallAnswer::lv1_status(r3, outputs);
            // CellGov chose the identifier, and marks the answer that gives it.
            if outputs[0] == 0x0141_0E40 {
                answer = answer.assuming(unmodelled("the identifier of the Ethernet transceiver"));
            }
            assert_eq!(
                control_with(&call, &identity, settings),
                HypercallDisposition::Answered(answer),
                "{:x?} {settings:?}",
                call.inputs
            );
        }
    }
}

#[test]
fn a_request_for_hardware_that_no_source_describes_is_a_refusal() {
    let wireless = PortFlags {
        wireless: 1,
        ..CONSOLE_PORT_FLAGS
    };
    let port_switch = PortFlags {
        port_switch: 1,
        ..CONSOLE_PORT_FLAGS
    };
    let cases = [
        (GET_HARDWARE_VALUE, 0, port_switch, OTHER_HARDWARE),
        (GET_HARDWARE_VALUE, 1, port_switch, OTHER_HARDWARE),
        (3, 2, port_switch, OTHER_HARDWARE),
        (3, 2, wireless, OTHER_HARDWARE),
        (7, 0, wireless, OTHER_HARDWARE),
        (9, 0, wireless, OTHER_HARDWARE),
        (11, 0, wireless, OTHER_HARDWARE),
    ];
    assert_eq!(cases.len(), 7);
    for (code, selector, port_flags, error) in cases {
        let call = request(code, [selector, 0, 0]);
        let settings = ControlSettings {
            port_flags,
            ..CONSOLE_SETTINGS
        };
        assert_eq!(
            control_with(&call, &SYNTHETIC_CONSOLE_IDENTITY, settings),
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
                number: NET_CONTROL,
                unit: call.unit,
                pc: call.pc,
                what: error.what,
            }),
            "request {code:#x} selector {selector} {port_flags:?}"
        );
    }
}

/// Sends hypercall `number` with `inputs` from r3, and gives r3, r4 and r5.
fn send(hv: &mut Hypervisor, number: u64, inputs: &[u64]) -> (u64, [u64; 2]) {
    let mut call = request(0, [0; 3]);
    call.number = number;
    call.inputs = [0; 8];
    call.inputs[..inputs.len()].copy_from_slice(inputs);
    let HypercallDisposition::Answered(answer) = hv.dispatch(&call) else {
        panic!("hypercall {number} {inputs:x?} refused");
    };
    let outputs = answer.outputs().expect("a table answer");
    (answer.r3, [outputs[0], outputs[1]])
}

/// - Store: [OFW-4.93 lv1 a:0x245000-0x24500C].
/// - Teardown: [OFW-4.93 lv1 a:0x23DFA8-0x23E108].
/// - Setup: [OFW-4.93 lv1 a:0x23E174-0x23E1F8].
#[test]
fn a_reopen_keeps_the_ip_address_and_the_wake_addresses_that_the_kernel_set() {
    const ADDRESS: u64 = 0x0200_0000_0001;
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    assert_eq!(send(&mut hv, OPEN_DEVICE, &[1, 0, 0]).0, 0);
    let wake_by_ip = [1, 0, 5, 2, 0, 1];
    assert_eq!(send(&mut hv, NET_CONTROL, &wake_by_ip).0, UNSUPPORTED);
    let low_word_0 = [1, 0, SET_IP_ADDRESS, 1 << 32];
    assert_eq!(send(&mut hv, NET_CONTROL, &low_word_0), (0, [0; 2]));
    assert_eq!(send(&mut hv, NET_CONTROL, &wake_by_ip).0, UNSUPPORTED);
    let set = [1, 0, SET_IP_ADDRESS, 0x5_C0A8_0002];
    assert_eq!(send(&mut hv, NET_CONTROL, &set), (0, [0; 2]));
    assert_eq!(hv.groups().network().ip_address(), 0xC0A8_0002);
    let add = [1, 0, 5, 6, ADDRESS, 0];
    assert_eq!(send(&mut hv, NET_CONTROL, &add), (0, [0; 2]));
    assert_eq!(send(&mut hv, CLOSE_DEVICE, &[1, 0]).0, 0);
    assert_eq!(send(&mut hv, OPEN_DEVICE, &[1, 0, 0]).0, 0);
    let network = hv.groups().network();
    assert_eq!(network.ip_address(), 0xC0A8_0002);
    assert_eq!(
        network.wake_addresses().slots(WakeList::Unicast)[0],
        ADDRESS
    );
    assert_eq!(send(&mut hv, NET_CONTROL, &wake_by_ip), (0, [0; 2]));
}
