use super::*;
use crate::answer::HypercallRefusal;
use crate::identity::SYNTHETIC_CONSOLE_IDENTITY;
use crate::Hypervisor;
use cellgov_event::UnitId;
use cellgov_time::GuestTicks;

const SEND_COMMAND: u64 = NET_DRIVER_WLAN_EURUS_SEND_COMMAND;
const PROXY: u64 = NET_DRIVER_WLAN_EURUS_PROXY;

const ABSENT: u64 = 0xFFFF_FFF0;
const R5: u64 = 0x4_FFFF_FFEF;

const WIRELESS: PortFlags = PortFlags {
    wireless: 1,
    ..CONSOLE_PORT_FLAGS
};

/// The call `number` from the 4.93 kernel's `sc`
/// [OFW-4.93 lv2_kernel a:0x80000000000A6D58]
/// [OFW-4.93 lv2_kernel a:0x80000000000A8004].
fn request(number: u64, inputs: [u64; 3]) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs: [inputs[0], inputs[1], inputs[2], 0, 0, 0, 0, 0],
        pc: if number == SEND_COMMAND {
            0x8000_0000_000A_6D58
        } else {
            0x8000_0000_000A_8004
        },
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

fn answered(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, [0; 7]))
}

fn refused(call: &HypercallRequest, what: UnmodelledError) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: call.number,
        unit: call.unit,
        pc: call.pc,
        what: what.what,
    })
}

/// [OFW-4.93 lv1 a:0x307BF0-0x307C2C]
/// [OFW-4.93 lv1 a:0x3079E4-0x307A2C]
/// [OFW-4.93 lv2_kernel a:0x80000000000A6D48-0x80000000000A6D58]
/// [OFW-4.93 lv2_kernel a:0x80000000000A7FF4-0x80000000000A8004]
#[test]
fn the_hypervisor_answers_195_and_196_before_any_open_and_keeps_no_state() {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    let before = hv.sync_term();
    for (number, inputs, expected) in [
        (SEND_COMMAND, [4463, 0x5BC, 0], ABSENT),
        (SEND_COMMAND, [4463, 0x5BD, 0], ABSENT),
        (SEND_COMMAND, [4463, 0x5BD, 1], R5),
        (SEND_COMMAND, [u64::MAX, 0, 1 << 63], R5),
        (PROXY, [0x10_0000, 4096, 0], ABSENT),
        (PROXY, [0x10_0001, 4095, 0], ABSENT),
        (PROXY, [0x10_0000, 4096, 1], R5),
        (PROXY, [0x10_0000, 4096, 1 << 63], R5),
    ] {
        let at = format!("{number} {inputs:x?}");
        assert_eq!(
            hv.dispatch(&request(number, inputs)),
            answered(expected),
            "{at}"
        );
        assert_eq!(hv.sync_term(), before, "{at}");
    }

    // Both handlers read the identity that the hypervisor serves.
    let mut no_mac = Hypervisor::new();
    no_mac.set_firmware("4.93");
    no_mac.set_console_identity(ConsoleIdentity {
        mac_address: 0,
        ..SYNTHETIC_CONSOLE_IDENTITY
    });
    for number in [SEND_COMMAND, PROXY] {
        let call = request(number, [0x10_0000, 4096, 0]);
        assert_eq!(
            no_mac.dispatch(&call),
            refused(&call, NO_MAC_ADDRESS),
            "{number}"
        );
    }
}

#[test]
fn each_input_gets_its_answer_or_its_typed_refusal() {
    const MAC: u64 = SYNTHETIC_CONSOLE_IDENTITY.mac_address;
    let read = Some("4.93");
    for (firmware, mac_address, flags, r5, expected) in [
        (None, MAC, CONSOLE_PORT_FLAGS, 1, Err(UNREAD_FIRMWARE)),
        (Some(""), MAC, CONSOLE_PORT_FLAGS, 1, Err(UNREAD_FIRMWARE)),
        (Some("4.92"), 0, WIRELESS, 0, Err(UNREAD_FIRMWARE)),
        (read, 0, CONSOLE_PORT_FLAGS, 0, Err(NO_MAC_ADDRESS)),
        (read, 0, WIRELESS, 1, Err(NO_MAC_ADDRESS)),
        (read, MAC, WIRELESS, 0, Err(HAS_ADAPTER)),
        (read, MAC, WIRELESS, 1, Ok(R5)),
    ] {
        let call = request(PROXY, [0x10_0000, 4096, r5]);
        let identity = ConsoleIdentity {
            mac_address,
            ..SYNTHETIC_CONSOLE_IDENTITY
        };
        let expected = match expected {
            Ok(r3) => answered(r3),
            Err(refusal) => refused(&call, refusal),
        };
        assert_eq!(
            wlan_call(&call, firmware, &identity, flags),
            expected,
            "{firmware:?} {mac_address:#x} {flags:?} {r5}"
        );
    }
}
