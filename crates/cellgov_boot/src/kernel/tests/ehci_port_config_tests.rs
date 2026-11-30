use cellgov_mem::{RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ehci::CONFIGFLAG_CF;

use super::super::machine_config::{PortState, MACHINE};
use super::{store_configflag, CFG, WORDS};

const IDLE: PortState = PortState {
    device_attached: false,
    over_current: false,
};

/// The code's own store of the Configure Flag.
const SET_CF: RegisterStore = RegisterStore {
    value: CONFIGFLAG_CF,
    own: u32::MAX,
};

#[test]
fn the_declared_machine_has_idle_root_ports() {
    assert_eq!(MACHINE.ports, IDLE);
}

#[test]
fn idle_ports_take_the_configure_flag() {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    assert!(store_configflag(&mut words, SET_CF, IDLE));
    assert_eq!(words[CFG], RegisterWord::known(CONFIGFLAG_CF));
}

#[test]
fn a_port_with_a_device_or_an_over_current_refuses_each_configflag_store() {
    let busy = [
        PortState {
            device_attached: true,
            over_current: false,
        },
        PortState {
            device_attached: false,
            over_current: true,
        },
    ];
    for ports in busy {
        for value in [0, CONFIGFLAG_CF] {
            let mut words = [RegisterWord::UNKNOWN; WORDS];
            let store = RegisterStore {
                value,
                own: u32::MAX,
            };
            assert!(
                !store_configflag(&mut words, store, ports),
                "{ports:?} {value}"
            );
            assert_eq!(words[CFG], RegisterWord::UNKNOWN, "{ports:?} {value}");
            assert_eq!(words, [RegisterWord::UNKNOWN; WORDS], "{ports:?} {value}");
        }
    }
}
