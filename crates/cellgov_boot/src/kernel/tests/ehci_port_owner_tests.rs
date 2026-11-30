//! The Port Owner of each port after a CONFIGFLAG store of 1, from what
//! that port held.
//!
//! [EHCI p:27 s:2.3.9] Port Owner goes to 0 when the Configure Flag changes from 0 to 1, and it is 1 whenever the Configure Flag is 0.

use cellgov_mem::{RegisterStore, RegisterWord};
use cellgov_ps3_abi::hw::ehci::{PORTSC_PO, PORTSC_PR};

use super::super::machine_config::MACHINE;
use super::{port_owner_after, store_configflag, CFG, PORT, REGISTER_COUNT, WORDS};

/// A PORTSC word with a known Port Reset of 0 and a known Port Owner of
/// `owner`.
fn owned(owner: u32) -> RegisterWord {
    RegisterWord {
        value: owner,
        known: PORTSC_PO | PORTSC_PR,
    }
}

/// The PORTSC words after a store of 1 to CONFIGFLAG, which held
/// `before`, while port 1 held a known Port Owner of 0 and port 2 a
/// known Port Owner of 1.
fn after_set(before: RegisterWord) -> [RegisterWord; REGISTER_COUNT - PORT] {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[CFG] = before;
    words[PORT] = owned(0);
    words[PORT + 1] = owned(PORTSC_PO);
    let store = RegisterStore {
        value: 1,
        own: u32::MAX,
    };
    assert!(store_configflag(&mut words, store, MACHINE.ports));
    assert_eq!(words[CFG], RegisterWord::known(1));
    words[PORT..REGISTER_COUNT]
        .try_into()
        .expect("one word per port")
}

#[test]
fn a_set_over_a_known_1_keeps_the_port_owner_of_each_port() {
    let ports = after_set(RegisterWord::known(1));
    assert_eq!(ports, [owned(0), owned(PORTSC_PO)]);
}

#[test]
fn a_set_over_an_unknown_flag_keeps_only_a_known_0_port_owner() {
    let ports = after_set(RegisterWord::UNKNOWN);
    let unknown_owner = RegisterWord {
        value: 0,
        known: PORTSC_PR,
    };
    assert_eq!(ports, [owned(0), unknown_owner]);
}

#[test]
fn port_owner_after_a_set_follows_the_flag_and_the_ports_own_owner() {
    let clear = RegisterWord::known(0);
    let set = RegisterWord::known(1);
    let unknown = RegisterWord::UNKNOWN;
    let zero = RegisterWord::known(0);
    let one = RegisterWord::known(PORTSC_PO);
    // (CONFIGFLAG before, the port's PORTSC before, Port Owner after)
    let cases = [
        (clear, one, zero),
        (clear, unknown, zero),
        (set, zero, zero),
        (set, one, one),
        (set, unknown, unknown),
        (unknown, zero, zero),
        (unknown, one, unknown),
        (unknown, unknown, unknown),
    ];
    assert_eq!(cases.len(), 8);
    for (before, port, owner) in cases {
        assert_eq!(
            owner_bit(port_owner_after(before, 1, port)),
            owner_bit(owner),
            "{before:?} {port:?}"
        );
    }
}

/// Bit [`PORTSC_PO`] of `word`, the only bit that `port_owner_after` gives.
fn owner_bit(word: RegisterWord) -> RegisterWord {
    RegisterWord {
        value: word.value & PORTSC_PO,
        known: word.known & PORTSC_PO,
    }
}
