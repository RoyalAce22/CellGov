use cellgov_mem::{GuestMemory, Line, RegisterStore, RegisterWord};

use super::super::machine_config::{MachineConfiguration, PortState, MACHINE};
use super::start_tests::own;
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
    assert_eq!(settable_status(&in_reset(), with_ports(IDLE)), 0);
    assert_eq!(settable_status(&UNKNOWN, with_ports(IDLE)) & RD_RHSC, 0);
}

#[test]
fn a_port_with_a_device_or_an_over_current_makes_rd_and_rhsc_settable_in_each_state() {
    for ports in [ATTACHED, OVER_CURRENT] {
        assert_eq!(
            settable_status(&in_reset(), with_ports(ports)),
            RD_RHSC,
            "{ports:?}"
        );
        let running = settable_status(&UNKNOWN, with_ports(ports));
        assert_eq!(running & RD_RHSC, RD_RHSC, "{ports:?}");
        assert_eq!(
            running & !RD_RHSC,
            settable_status(&UNKNOWN, with_ports(IDLE)),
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

/// The machine configuration of the run with the ports in the state
/// `ports`.
fn with_ports(ports: PortState) -> MachineConfiguration {
    MachineConfiguration { ports, ..MACHINE }
}

/// Applies `store` to the word at `index` under `machine`, and returns
/// whether the rule accepts it.
fn store_under(
    mem: &GuestMemory,
    words: &mut [RegisterWord; WORDS],
    index: usize,
    store: RegisterStore,
    machine: MachineConfiguration,
) -> bool {
    store_register_under::<0>(words, index, store, mem.dma_view(), machine)
}

#[test]
fn a_software_reset_leaves_rd_and_rhsc_unknown_while_a_port_is_not_idle() {
    // [OHCI p:112 s:7.1.3] A software reset should not reset the Root Hub or signal reset on its downstream ports.
    // [OHCI p:107 s:6.5.7] HC sets RHSC on each change of a bit of HcRhStatus or HcRhPortStatus.
    let mem = GuestMemory::new(0x1000);
    let rows = [
        (IDLE, 0, Line::Low),
        (ATTACHED, RD_RHSC, Line::Unknown),
        (OVER_CURRENT, RD_RHSC, Line::Unknown),
    ];
    for (ports, unknown, line) in rows {
        let machine = with_ports(ports);
        let mut words = INITIAL;
        assert!(store_under(
            &mem,
            &mut words,
            COMMAND,
            own(HC_COMMAND_STATUS_HCR),
            machine
        ));
        let status = RegisterWord {
            value: 0,
            known: HC_INTERRUPT_STATUS_DEFINED & !unknown,
        };
        assert_eq!(words[STATUS], status, "{ports:?}");
        let enable = own(HC_INTERRUPT_MIE | HC_INTERRUPT_RHSC);
        assert!(store_under(&mem, &mut words, ENABLE, enable, machine));
        assert_eq!(request(&words), line, "{ports:?}");
    }
}

#[test]
fn a_software_reset_keeps_the_unrecoverable_error_it_found_while_no_error_is_settable() {
    // [OHCI p:114 s:7.1.4] Each status bit has the reset value 0b, and HCD clears UE after HC has been reset.
    // The reset moves the controller to USBSUSPEND, so no source is
    // settable on an idle Root Hub, and a known or unknown UE stays as it was.
    let mem = GuestMemory::new(0x1000);
    let rows = [
        (
            "known 1",
            RegisterWord {
                value: HC_INTERRUPT_UE,
                known: HC_INTERRUPT_UE,
            },
            RegisterWord {
                value: HC_INTERRUPT_UE,
                known: HC_INTERRUPT_STATUS_DEFINED,
            },
        ),
        (
            "unknown",
            RegisterWord::UNKNOWN,
            RegisterWord {
                value: 0,
                known: HC_INTERRUPT_STATUS_DEFINED & !HC_INTERRUPT_UE,
            },
        ),
    ];
    assert_eq!(rows.len(), 2);
    for (name, before, after) in rows {
        let mut words = INITIAL;
        words[STATUS] = before;
        assert!(
            store_under(
                &mem,
                &mut words,
                COMMAND,
                own(HC_COMMAND_STATUS_HCR),
                with_ports(IDLE)
            ),
            "{name}"
        );
        assert_eq!(words[STATUS], after, "{name}");
    }
}

#[test]
fn an_error_before_reset_leaves_the_error_settable_where_a_walk_already_made_it_so() {
    // [OHCI p:114 s:7.1.4] HC sets UE when it detects a system error not related to USB.
    let faulted = MachineConfiguration {
        companion_error_before_reset: true,
        ..MACHINE
    };
    assert_eq!(
        settable_status(&UNKNOWN, MACHINE) & HC_INTERRUPT_UE,
        HC_INTERRUPT_UE
    );
    assert_eq!(
        settable_status(&UNKNOWN, faulted) & HC_INTERRUPT_UE,
        HC_INTERRUPT_UE
    );
}

#[test]
fn a_start_with_a_port_that_is_not_idle_makes_rd_and_rhsc_unknown() {
    // [OHCI p:107 s:6.5.7] HC sets RHSC on each change of a bit of HcRhStatus or HcRhPortStatus.
    // [OHCI p:113 s:7.1.4] HC sets a status bit when its event occurs.
    let mem = start_tests::kernel_tree();
    let mut kernel = start_tests::before_start(&mem);
    assert_eq!(kernel[STATUS].known & RD_RHSC, RD_RHSC);
    let rhsc_disabled = {
        let mut words = kernel;
        assert!(store_under(
            &mem,
            &mut words,
            DISABLE,
            own(HC_INTERRUPT_RHSC),
            MACHINE
        ));
        words
    };
    for ports in [ATTACHED, OVER_CURRENT] {
        let machine = with_ports(ports);
        let mut words = rhsc_disabled;
        let start = start_tests::start_of(&words);
        assert!(
            store_under(&mem, &mut words, CONTROL, start, machine),
            "{ports:?}"
        );
        assert_eq!(words[STATUS].known & RD_RHSC, 0, "{ports:?}");
        let before = kernel;
        let start = start_tests::start_of(&kernel);
        assert!(
            !store_under(&mem, &mut kernel, CONTROL, start, machine),
            "{ports:?}"
        );
        assert_eq!(kernel, before, "{ports:?}");
    }
    let start = start_tests::start_of(&kernel);
    assert!(store_under(
        &mem,
        &mut kernel,
        CONTROL,
        start,
        with_ports(IDLE)
    ));
    assert_eq!(kernel[STATUS].known & RD_RHSC, RD_RHSC);
}

#[test]
fn an_error_before_reset_keeps_unrecoverable_error_settable_until_the_software_reset() {
    // [OHCI p:114 s:7.1.4] Each status bit has the reset value 0b, and HCD clears UE after HC has been reset.
    // The machine configuration declares the error; no capture gives it.
    let mem = GuestMemory::new(0x1000);
    let faulted = MachineConfiguration {
        companion_error_before_reset: true,
        ..MACHINE
    };
    let mut reset_seen = in_reset();
    reset_seen[COMMAND] = RegisterWord::known(0);
    let rows = [
        (faulted, in_reset(), 0),
        (faulted, reset_seen, HC_INTERRUPT_UE),
        (MACHINE, in_reset(), HC_INTERRUPT_UE),
    ];
    for (machine, mut words, known) in rows {
        assert!(store_under(
            &mem,
            &mut words,
            STATUS,
            own(HC_INTERRUPT_UE),
            machine
        ));
        assert_eq!(words[STATUS].known & HC_INTERRUPT_UE, known, "{machine:?}");
        assert_eq!(words[STATUS].value & HC_INTERRUPT_UE, 0, "{machine:?}");
    }
}
