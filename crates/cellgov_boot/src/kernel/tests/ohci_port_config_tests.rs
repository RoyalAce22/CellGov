use cellgov_mem::RegisterWord;

use super::super::machine_config::{MachineConfiguration, PortState, MACHINE};
use super::*;

const UNKNOWN: [RegisterWord; WORDS] = [RegisterWord::UNKNOWN; WORDS];

const IDLE: PortState = PortState {
    device_attached: false,
    over_current: false,
};

const ATTACHED: PortState = PortState {
    device_attached: true,
    over_current: false,
};

const OVER_CURRENT: PortState = PortState {
    device_attached: false,
    over_current: true,
};

/// The sources that a port with a device or an over-current can set:
/// ResumeDetected and RootHubStatusChange.
const RD_RHSC: u32 = HC_INTERRUPT_RD | HC_INTERRUPT_RHSC;

/// `UNKNOWN` with HCFS a known USBRESET, so that no frame or walked
/// source is settable.
fn in_reset() -> [RegisterWord; WORDS] {
    let mut words = UNKNOWN;
    words[CONTROL] = RegisterWord {
        value: HCFS_USB_RESET,
        known: HC_CONTROL_HCFS,
    };
    words
}

#[test]
fn idle_root_hub_ports_set_no_port_source() {
    assert_eq!(settable_status(&in_reset(), IDLE), 0);
    assert_eq!(settable_status(&UNKNOWN, IDLE) & RD_RHSC, 0);
}

#[test]
fn a_port_with_a_device_or_an_over_current_makes_rd_and_rhsc_settable_in_each_state() {
    for ports in [ATTACHED, OVER_CURRENT] {
        assert_eq!(settable_status(&in_reset(), ports), RD_RHSC, "{ports:?}");
        let running = settable_status(&UNKNOWN, ports);
        assert_eq!(running & RD_RHSC, RD_RHSC, "{ports:?}");
        assert_eq!(
            running & !RD_RHSC,
            settable_status(&UNKNOWN, IDLE),
            "{ports:?}"
        );
    }
}

#[test]
fn the_declared_machine_keeps_unrecoverable_error_a_known_0() {
    let status = RegisterWord {
        value: 0,
        known: HC_INTERRUPT_UE,
    };
    assert_eq!(INITIAL[STATUS], status);
}

#[test]
fn a_machine_with_an_error_before_reset_leaves_unrecoverable_error_unknown() {
    let machine = MachineConfiguration {
        companion_error_before_reset: true,
        ..MACHINE
    };
    let words = initial_words(machine);
    assert_eq!(words[STATUS].known & HC_INTERRUPT_UE, 0);
    assert_eq!(words[STATUS], RegisterWord::UNKNOWN);
    for index in (0..WORDS).filter(|&i| i != STATUS) {
        assert_eq!(words[index], INITIAL[index], "{index}");
    }
}
