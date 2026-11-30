//! PORTSC as words of the controller's register file: the reset, the
//! Port Owner that CONFIGFLAG gives, and the kernel's port status load.

use cellgov_mem::{
    ByteRange, GuestAddr, GuestMemory, MemError, RegisterStore, RegisterWord, StagedWrite,
    StagingMemory,
};
use cellgov_ps3_abi::hw::ehci::{
    CONFIGFLAG, EHCI_CONTROLLERS, EHCI_PORTS, EHCI_PORT_READERS, PORTSC, PORTSC_CCS,
    PORTSC_LINE_STATUS, PORTSC_OCA, PORTSC_PED, PORTSC_PO, PORTSC_PP, PORTSC_PR, PORTSC_SUSPEND,
    USBCMD,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::super::declare_device_mmio;
use super::super::machine_config::{PortState, MACHINE};
use super::{
    apply_store, port_after_reset, port_owner_after, store_configflag, test_memory, CFG, CMD, PORT,
    REGISTERS, REGISTER_COUNT, STS, WORDS,
};

/// [OFW-4.93 lv2_kernel a:0x80000000002438DC] lwz r3,68(r9): the kernel's load of PORTSC.
const PORT_STATUS_LOAD: u64 = 0x8000_0000_0024_38DC;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EE4] stw r0,64(r10): the kernel's CONFIGFLAG store.
const CFG_STORE: u64 = 0x8000_0000_0024_5EE4;

/// [EHCI p:21 s:2.3.2] Bit 12 of USBSTS is HCHalted.
const HALTED: u32 = 1 << 12;
/// [EHCI p:20 s:2.3.1] Bit 1 of USBCMD is HCRESET.
const HCRESET: u32 = 1 << 1;

const ATTACHED: PortState = PortState {
    device_attached: true,
    over_current: false,
};

/// The six bits that the kernel's port status load uses, without Port
/// Power.
const STATUS_BITS: u32 = PORTSC_CCS | PORTSC_PED | PORTSC_OCA | PORTSC_SUSPEND | PORTSC_PR;

#[test]
fn the_file_holds_portsc_of_each_port_after_the_named_registers() {
    assert_eq!(REGISTER_COUNT - PORT, EHCI_PORTS);
    let ports: Vec<u64> = REGISTERS[PORT..].to_vec();
    assert_eq!(ports, [PORTSC, PORTSC + 4]);
}

#[test]
fn a_reset_with_idle_ports_leaves_only_port_power_and_line_status_unknown() {
    let word = port_after_reset(MACHINE.ports);
    assert_eq!(word.known, !(PORTSC_PP | PORTSC_LINE_STATUS));
    // [EHCI p:26 s:2.3.9] The default is 00002000h or 00003000h: Port
    // Owner, and Port Power when PPC is 0.
    assert_eq!(word.value, PORTSC_PO);
    assert_eq!(word.known & STATUS_BITS, STATUS_BITS);
}

#[test]
fn a_reset_with_a_device_keeps_only_port_reset_and_port_owner_known() {
    let word = port_after_reset(ATTACHED);
    assert_eq!(word.known, PORTSC_PR | PORTSC_PO);
    assert_eq!(word.value, PORTSC_PO);
}

#[test]
fn the_reset_store_sets_each_portsc_word() {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[STS] = RegisterWord::known(HALTED);
    words[CMD] = RegisterWord::known(0);
    let store = RegisterStore {
        value: HCRESET,
        own: u32::MAX,
    };
    let mem = GuestMemory::new(0x1000);
    assert!(apply_store(
        "4.93",
        &[],
        &[],
        &mut words,
        CMD,
        store,
        test_memory(&mem)
    ));
    for (index, word) in words[PORT..REGISTER_COUNT].iter().enumerate() {
        assert_eq!(*word, port_after_reset(MACHINE.ports), "{index}");
    }
}

#[test]
fn port_owner_follows_the_configure_flag() {
    let clear = RegisterWord::known(0);
    let set = RegisterWord::known(1);
    // (CONFIGFLAG before, the stored flag, Port Owner after)
    let cases = [
        (clear, 0, RegisterWord::known(PORTSC_PO)),
        (set, 0, RegisterWord::known(PORTSC_PO)),
        (RegisterWord::UNKNOWN, 0, RegisterWord::known(PORTSC_PO)),
        (clear, 1, RegisterWord::known(0)),
        (set, 1, RegisterWord::UNKNOWN),
        (RegisterWord::UNKNOWN, 1, RegisterWord::UNKNOWN),
    ];
    assert_eq!(cases.len(), 6);
    for (before, flag, owner) in cases {
        assert_eq!(port_owner_after(before, flag), owner, "{before:?} {flag}");
    }
}

#[test]
fn a_set_over_a_configure_flag_that_is_not_a_known_0_leaves_each_port_owner_unknown() {
    let held = RegisterWord {
        value: PORTSC_PO | PORTSC_PR,
        known: PORTSC_PO | PORTSC_PR,
    };
    let befores = [RegisterWord::known(1), RegisterWord::UNKNOWN];
    assert_eq!(befores.len(), 2);
    for before in befores {
        let mut words = [RegisterWord::UNKNOWN; WORDS];
        words[CFG] = before;
        words[PORT..REGISTER_COUNT].fill(held);
        let store = RegisterStore {
            value: 1,
            own: u32::MAX,
        };
        assert!(
            store_configflag(&mut words, store, MACHINE.ports),
            "{before:?}"
        );
        assert_eq!(words[CFG], RegisterWord::known(1), "{before:?}");
        // Port Owner is unknown; the other known bit is kept.
        let kept = RegisterWord {
            value: PORTSC_PR,
            known: PORTSC_PR,
        };
        for word in &words[PORT..REGISTER_COUNT] {
            assert_eq!(*word, kept, "{before:?}");
        }
    }
}

/// The real address of the operational base of the first 4.93
/// controller.
fn base() -> u64 {
    let c = EHCI_CONTROLLERS
        .iter()
        .find(|c| c.firmware == "4.93")
        .expect("a 4.93 controller");
    MMIO_REAL_BASE + c.region + c.operational
}

/// Commits a store of `value` to the register at `real` through the
/// staging drain, as the commit pipeline does.
fn commit(mem: &mut GuestMemory, real: u64, value: u32) -> Result<(), MemError> {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    let mut staging = StagingMemory::new();
    staging.stage(StagedWrite::new(range, &value.to_be_bytes()));
    let drained = staging.drain_into(mem).map(|_| ());
    staging.clear();
    drained
}

/// A 4.93 memory with the device MMIO declared and the first controller
/// halted and reset by stores, then its Configure Flag set.
fn configured_memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    commit(&mut mem, base() + USBCMD, 0).unwrap();
    commit(&mut mem, base() + USBCMD, HCRESET).unwrap();
    assert!(mem.register_store_accepted(base() + CONFIGFLAG, 1, CFG_STORE));
    commit(&mut mem, base() + CONFIGFLAG, 1).unwrap();
    mem
}

#[test]
fn the_kernels_port_status_load_keeps_port_power() {
    assert_eq!(EHCI_PORT_READERS.len(), 1);
    let read = EHCI_PORT_READERS[0];
    assert_eq!(read.reader, PORT_STATUS_LOAD);
    assert_eq!(read.kept, STATUS_BITS | PORTSC_PP);
}

#[test]
fn the_device_mmio_declares_the_port_status_load_as_a_reader_of_each_portsc_word() {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    let read = EHCI_PORT_READERS[0];
    let controllers: Vec<_> = EHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .collect();
    assert!(!controllers.is_empty());
    for c in controllers {
        let base = MMIO_REAL_BASE + c.region + c.operational;
        for port in 0..EHCI_PORTS as u64 {
            let real = base + PORTSC + 4 * port;
            assert_eq!(
                mem.declare_register_reader(real, read.reader, read.kept, None),
                Err(MemError::RegisterReaderRepeated {
                    real,
                    reader: read.reader
                }),
                "{c:?} {port}"
            );
        }
    }
}

#[test]
fn after_the_reset_each_port_takes_the_controller_and_the_load_stops_on_port_power() {
    let mem = configured_memory();
    for port in 0..EHCI_PORTS as u64 {
        let real = base() + PORTSC + 4 * port;
        let word = mem.register_word(real).expect("a PORTSC word");
        let mut expected = port_after_reset(MACHINE.ports);
        expected.value &= !PORTSC_PO;
        assert_eq!(word, expected, "{port}");
        assert_eq!(word.known & PORTSC_PP, 0, "{port}");
        assert_eq!(mem.register_read(real, PORT_STATUS_LOAD), None, "{port}");
    }
}

#[test]
fn the_rule_refuses_each_portsc_store() {
    let mem = configured_memory();
    for port in 0..EHCI_PORTS as u64 {
        let real = base() + PORTSC + 4 * port;
        for value in [0, PORTSC_PP, PORTSC_PR] {
            assert!(
                !mem.register_store_accepted(real, value, 0),
                "{port} {value:x}"
            );
        }
    }
}
