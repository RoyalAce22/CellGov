//! The kernel's Port Power store to PORTSC: the load that tests Port
//! Power, the store that sets it, and the stores the rule refuses.

use cellgov_mem::{
    ByteRange, GuestAddr, GuestMemory, MemError, RegisterStore, RegisterWord, StagedWrite,
    StagingMemory,
};
use cellgov_ps3_abi::hw::ehci::{
    EhciController, CONFIGFLAG, EHCI_CONTROLLERS, EHCI_PORTS, EHCI_PORT_POWER_SETS,
    EHCI_PORT_READERS, PORTSC, PORTSC_CSC, PORTSC_LINE_STATUS, PORTSC_OCC, PORTSC_PEC, PORTSC_PO,
    PORTSC_PP, PORTSC_PR, USBCMD,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::super::declare_device_mmio;
use super::super::machine_config::{PortState, MACHINE};
use super::{apply_store, port_after_reset, store_port_bits, test_memory, PORT, STS, WORDS};

/// [OFW-4.93 lv2_kernel a:0x8000000000243C18] lwz r9,68(r4): the kernel's load of PORTSC.
const POWER_LOAD: u64 = 0x8000_0000_0024_3C18;
/// [OFW-4.93 lv2_kernel a:0x8000000000243C2C] stw r0,68(r4): the kernel's store of PORTSC.
const POWER_STORE: u64 = 0x8000_0000_0024_3C2C;
/// [OFW-4.93 lv2_kernel a:0x8000000000245EE4] stw r0,64(r10): the kernel's CONFIGFLAG store.
const CFG_STORE: u64 = 0x8000_0000_0024_5EE4;
/// [EHCI p:20 s:2.3.1] Bit 1 of USBCMD is HCRESET.
const HCRESET: u32 = 1 << 1;

const ATTACHED: PortState = PortState {
    device_attached: true,
    over_current: false,
};

/// PORTSC after the reset and the Configure Flag store, with Port Power
/// as `power`: `None` unknown, else that known value.
fn word(power: Option<bool>) -> RegisterWord {
    let mut word = port_after_reset(MACHINE.ports, None);
    word.value &= !PORTSC_PO;
    if let Some(on) = power {
        word.known |= PORTSC_PP;
        word.value |= if on { PORTSC_PP } else { 0 };
    }
    word
}

/// The kernel's store over `word`: the loaded word with Port Power set.
/// The code sets Port Power and each known bit; the store passes back
/// Line Status.
fn kernel_store(word: RegisterWord) -> RegisterStore {
    RegisterStore {
        value: word.value | PORTSC_PP,
        own: (word.known | PORTSC_PP) & !PORTSC_LINE_STATUS,
    }
}

/// Applies `store` to PORTSC of port 1 holding `held`, with `ports`.
fn apply(held: RegisterWord, store: RegisterStore, ports: PortState) -> Option<RegisterWord> {
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[PORT] = held;
    store_port_bits("4.93", EHCI_PORT_POWER_SETS, &mut words, PORT, store, ports)
        .then_some(words[PORT])
}

#[test]
fn the_kernels_port_power_row_loads_and_stores_portsc_with_port_power() {
    assert_eq!(EHCI_PORT_POWER_SETS.len(), 1);
    let set = EHCI_PORT_POWER_SETS[0];
    assert_eq!(
        (set.firmware, set.reader, set.store),
        ("4.93", POWER_LOAD, POWER_STORE)
    );
    assert_eq!(set.bits, PORTSC_PP);
}

#[test]
fn the_power_store_leaves_port_power_a_known_1_under_each_ppc_reading() {
    // PPC = 1: Port Power held 0; PPC = 0: a read-only 1; or not known.
    // The Port Owner is a known 0 or a known 1: the code stores it back.
    for (power, owner) in [Some(false), Some(true), None]
        .into_iter()
        .flat_map(|power| [(power, 0), (power, PORTSC_PO)])
    {
        let mut held = word(power);
        held.value |= owner;
        let after = apply(held, kernel_store(held), MACHINE.ports).expect("accepted");
        assert_eq!(after.known & PORTSC_PP, PORTSC_PP, "{power:?} {owner:x}");
        assert_eq!(after.value & PORTSC_PP, PORTSC_PP, "{power:?} {owner:x}");
        assert_eq!(
            after.known & !PORTSC_PP,
            held.known & !PORTSC_PP,
            "{power:?} {owner:x}"
        );
        assert_eq!(
            after.value & !PORTSC_PP,
            held.value & !PORTSC_PP,
            "{power:?} {owner:x}"
        );
    }
}

#[test]
fn the_rule_refuses_each_portsc_store_that_is_not_the_power_store() {
    let held = word(Some(false));
    let power = kernel_store(held);
    let mut pr_unknown = held;
    pr_unknown.known &= !PORTSC_PR;
    let cases: &[(&str, RegisterWord, RegisterStore, PortState)] = &[
        ("a device on a port", held, power, ATTACHED),
        (
            "Port Power not set",
            held,
            RegisterStore {
                value: held.value,
                own: power.own,
            },
            MACHINE.ports,
        ),
        (
            "Port Power not the code's own",
            held,
            RegisterStore {
                value: power.value,
                own: power.own & !PORTSC_PP,
            },
            MACHINE.ports,
        ),
        (
            "Port Reset changed",
            held,
            RegisterStore {
                value: power.value | PORTSC_PR,
                own: power.own,
            },
            MACHINE.ports,
        ),
        (
            "Port Reset unknown and the code's own",
            pr_unknown,
            power,
            MACHINE.ports,
        ),
    ];
    for (name, held, store, ports) in cases {
        assert_eq!(apply(*held, *store, *ports), None, "{name}");
    }
}

#[test]
fn the_rule_refuses_a_power_store_that_writes_1_to_a_change_bit() {
    for change in [PORTSC_CSC, PORTSC_PEC, PORTSC_OCC] {
        let mut held = word(Some(false));
        held.value |= change;
        assert_eq!(
            apply(held, kernel_store(held), MACHINE.ports),
            None,
            "{change:x}"
        );
    }
}

#[test]
fn the_power_store_form_is_taken_at_a_port_word_and_refused_at_the_status_word() {
    let mem = GuestMemory::new(0x1000);
    let held = word(Some(false));
    for (index, taken) in [(STS, false), (PORT, true)] {
        let mut words = [RegisterWord::UNKNOWN; WORDS];
        words[index] = held;
        let store = kernel_store(held);
        let accepted = apply_store(
            "4.93",
            &[],
            &[],
            &mut words,
            index,
            store,
            test_memory(&mem),
        );
        assert_eq!(accepted, taken, "{index}");
        assert_eq!(words[index] == held, !taken, "{index}");
    }
}

#[test]
fn a_firmware_with_no_power_row_takes_no_portsc_store() {
    let held = word(Some(false));
    let mut words = [RegisterWord::UNKNOWN; WORDS];
    words[PORT] = held;
    let accepted = store_port_bits(
        "4.92",
        EHCI_PORT_POWER_SETS,
        &mut words,
        PORT,
        kernel_store(held),
        MACHINE.ports,
    );
    assert!(!accepted);
    assert_eq!(words[PORT], held);
}

/// The 4.93 controllers, with the real address of the operational base
/// of each.
fn controllers() -> Vec<(EhciController, u64)> {
    let found: Vec<_> = EHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .map(|c| (*c, MMIO_REAL_BASE + c.region + c.operational))
        .collect();
    assert_eq!(found.len(), 2);
    found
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

/// A 4.93 memory with the device MMIO declared and each controller
/// halted and reset by stores, then its Configure Flag set.
fn configured_memory() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    for (_, base) in controllers() {
        commit(&mut mem, base + USBCMD, 0).unwrap();
        commit(&mut mem, base + USBCMD, HCRESET).unwrap();
        assert!(mem.register_store_accepted(base + CONFIGFLAG, 1, CFG_STORE));
        commit(&mut mem, base + CONFIGFLAG, 1).unwrap();
    }
    mem
}

/// The bits of the word at `real` that the load at `reader` gets, of
/// `kept`, or `None` when the load stops.
fn loaded(mem: &GuestMemory, real: u64, reader: u64, kept: u32) -> Option<u32> {
    mem.register_read(real, reader)
        .map(|(_, bytes)| u32::from_be_bytes(bytes.try_into().unwrap()) & kept)
}

#[test]
fn the_device_mmio_declares_the_power_load_and_store_on_each_portsc_word() {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    let mut seen = 0;
    for c in EHCI_CONTROLLERS.iter().filter(|c| c.firmware == "4.93") {
        let base = MMIO_REAL_BASE + c.region + c.operational;
        for port in 0..EHCI_PORTS as u64 {
            let real = base + PORTSC + 4 * port;
            assert_eq!(
                mem.declare_register_reader(real, POWER_LOAD, PORTSC_PP, None),
                Err(MemError::RegisterReaderRepeated {
                    real,
                    reader: POWER_LOAD
                }),
                "{c:?} {port}"
            );
            assert_eq!(
                mem.declare_register_writer(real, POWER_STORE),
                Err(MemError::RegisterWriterRepeated {
                    real,
                    store: POWER_STORE
                }),
                "{c:?} {port}"
            );
            seen += 1;
        }
    }
    assert!(seen >= EHCI_PORTS);
}

#[test]
fn the_loads_read_port_power_0_with_ppc_1_stop_with_no_ppc_and_read_1_after_the_power_store() {
    let mut mem = configured_memory();
    let status_load = EHCI_PORT_READERS[0].reader;
    // [EHCI p:26 s:2.3.9] After the reset Port Power is the inverse of
    // PPC. (device, PPC, the Port Power that both loads read before the
    // power store: none when the load stops)
    let cases = [(1, Some(true), Some(0)), (2, None, None)];
    assert_eq!(cases.len(), 2);
    for ((c, base), (device, ppc, before)) in controllers().into_iter().zip(cases) {
        assert_eq!((c.device, c.port_power_control), (device, ppc));
        for port in 0..EHCI_PORTS as u64 {
            let real = base + PORTSC + 4 * port;
            for reader in [POWER_LOAD, status_load] {
                let got = loaded(&mem, real, reader, PORTSC_PP);
                assert_eq!(got, before, "{device} {port} {reader:x}");
            }
            assert!(
                mem.register_store_accepted(real, PORTSC_PP, POWER_STORE),
                "{device} {port}"
            );
            commit(&mut mem, real, PORTSC_PP).unwrap();
            let after = mem.register_word(real).expect("a PORTSC word");
            assert_eq!(after.known & PORTSC_LINE_STATUS, 0, "{device} {port}");
            for reader in [POWER_LOAD, status_load] {
                let got = loaded(&mem, real, reader, PORTSC_PP);
                assert_eq!(got, Some(PORTSC_PP), "{device} {port} {reader:x}");
            }
        }
    }
}
