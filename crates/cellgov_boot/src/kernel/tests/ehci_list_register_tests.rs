//! ASYNCLISTADDR and PERIODICLISTBASE of a 4.93 kernel run: the store of
//! each schedule list's address after the controller reset.

use cellgov_mem::{GuestMemory, MemError, RegisterWord};
use cellgov_ps3_abi::hw::ehci::{
    ASYNCLISTADDR, EHCI_CONTROLLERS, PERIODICLISTBASE, USBCMD, USBCMD_HCRESET, USBCMD_RESET_VALUE,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::declare_device_mmio;
use super::ehci_setup_tests::store;

/// One list register and the kernel store that writes it.
struct ListRegister {
    name: &'static str,
    /// The offset of the register from the operational registers.
    register: u64,
    /// The address of the kernel instruction that stores the list address.
    store_pc: u64,
    /// The list address that the kernel stores.
    value: u32,
    /// The word that the register holds after the store.
    held: RegisterWord,
}

/// A 32-byte aligned bus address of a queue head.
const HEAD: u32 = 0x0012_3440;

/// A 4-Kbyte aligned bus address of a frame list.
const FRAME_LIST: u32 = 0x0012_3000;

/// [OFW-4.93 lv2_kernel a:0x8000000000245CEC] stw r3,24(r28): the store of the first queue head's address.
const ASYNC_LIST_STORE: u64 = 0x8000_0000_0024_5CEC;

/// [OFW-4.93 lv2_kernel a:0x8000000000245E6C] stw r3,20(r29): the store of the periodic frame list's address.
const PERIODIC_LIST_STORE: u64 = 0x8000_0000_0024_5E6C;

/// [EHCI p:25 s:2.3.6] Bits 31:12 hold the base address; bits 11:0 are undefined during runtime.
const PERIODIC_HELD: RegisterWord = RegisterWord {
    value: FRAME_LIST,
    known: 0xFFFF_F000,
};

const LISTS: &[ListRegister] = &[
    ListRegister {
        name: "ASYNCLISTADDR",
        register: ASYNCLISTADDR,
        store_pc: ASYNC_LIST_STORE,
        value: HEAD,
        held: RegisterWord::known(HEAD),
    },
    ListRegister {
        name: "PERIODICLISTBASE",
        register: PERIODICLISTBASE,
        store_pc: PERIODIC_LIST_STORE,
        value: FRAME_LIST,
        held: PERIODIC_HELD,
    },
];

fn declared() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    mem
}

/// The real address of USBCMD and of the list register of the first 4.93
/// controller.
fn registers(row: &ListRegister) -> [u64; 2] {
    let c = EHCI_CONTROLLERS
        .iter()
        .find(|c| c.firmware == "4.93")
        .expect("a 4.93 controller");
    let base = MMIO_REAL_BASE + c.region + c.operational;
    [base + USBCMD, base + row.register]
}

/// Runs the kernel's halt and reset: a clear of Run/Stop, then a set of
/// HCRESET.
fn reset(mem: &mut GuestMemory, row: &ListRegister) {
    let [cmd, _] = registers(row);
    store(mem, cmd, 0).unwrap();
    store(mem, cmd, USBCMD_HCRESET).unwrap();
}

#[test]
fn the_kernel_store_after_the_reset_holds_the_list_address() {
    assert_eq!(LISTS.len(), 2);
    for row in LISTS {
        let name = row.name;
        let mut mem = declared();
        let [_, list] = registers(row);
        assert_eq!(
            mem.register_word(list),
            Some(RegisterWord::UNKNOWN),
            "{name} before the reset"
        );
        reset(&mut mem, row);
        assert!(
            mem.register_store_accepted(list, row.value, row.store_pc),
            "{name}: store of 0x{:x} at 0x{:x} after the reset",
            row.value,
            row.store_pc
        );
        store(&mut mem, list, row.value).unwrap();
        assert_eq!(
            mem.register_word(list),
            Some(row.held),
            "{name} after the store of 0x{:x}",
            row.value
        );
    }
}

#[test]
fn a_list_store_by_another_instruction_or_before_the_reset_is_refused() {
    assert_eq!(LISTS.len(), 2);
    for row in LISTS {
        let name = row.name;
        let [_, list] = registers(row);
        let mut mem = declared();
        assert!(
            !mem.register_store_accepted(list, row.value, row.store_pc),
            "{name}: store at 0x{:x} before the reset",
            row.store_pc
        );
        assert_eq!(
            store(&mut mem, list, row.value),
            Err(MemError::RegisterStoreRefused { real: list }),
            "{name}: store of 0x{:x} before the reset",
            row.value
        );
        reset(&mut mem, row);
        assert!(
            !mem.register_store_accepted(list, row.value, row.store_pc + 4),
            "{name}: store at 0x{:x} after the reset",
            row.store_pc + 4
        );
        assert_eq!(
            mem.register_word(list),
            Some(RegisterWord::UNKNOWN),
            "{name} after the refused stores"
        );
    }
}

#[test]
fn a_host_controller_reset_returns_the_list_register_to_unknown() {
    assert_eq!(LISTS.len(), 2);
    for row in LISTS {
        let name = row.name;
        let mut mem = declared();
        let [cmd, list] = registers(row);
        reset(&mut mem, row);
        store(&mut mem, list, row.value).unwrap();
        // A second reset keeps the known bits of USBCMD that the first one set.
        store(&mut mem, cmd, USBCMD_RESET_VALUE | USBCMD_HCRESET).unwrap();
        assert_eq!(
            mem.register_word(list),
            Some(RegisterWord::UNKNOWN),
            "{name} after a second reset"
        );
    }
}

#[test]
fn a_load_of_the_list_register_gets_no_word() {
    assert_eq!(LISTS.len(), 2);
    for row in LISTS {
        let name = row.name;
        let mut mem = declared();
        let [_, list] = registers(row);
        reset(&mut mem, row);
        store(&mut mem, list, row.value).unwrap();
        assert_eq!(
            mem.register_read(list, row.store_pc),
            None,
            "{name}: load at 0x{:x}",
            row.store_pc
        );
    }
}
