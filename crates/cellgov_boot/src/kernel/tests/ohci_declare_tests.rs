//! The kernel's halt of each OpenHCI companion controller at 4.93,
//! through the declared device MMIO.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::ohci::{
    HCFS_USB_RESET, HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_CONTROL_HCFS,
    HC_INTERRUPT_DISABLE, HC_INTERRUPT_ENABLE, HC_INTERRUPT_SOURCES, OHCI_CONTROLLERS,
};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::declare_device_mmio;
use super::ehci_setup_tests::store;

/// [OFW-4.93 lv2_kernel a:0x800000000024A820] stw r0,20(r11).
pub(super) const DISABLE_STORE: u64 = 0x8000_0000_0024_A820;
/// [OFW-4.93 lv2_kernel a:0x800000000024A824] lwz r0,4(r11).
const CONTROL_READ: u64 = 0x8000_0000_0024_A824;
/// [OFW-4.93 lv2_kernel a:0x800000000024A830] stw r0,4(r11).
pub(super) const LIST_STORE: u64 = 0x8000_0000_0024_A830;
/// [OFW-4.93 lv2_kernel a:0x800000000024A838] stw r9,8(r11).
pub(super) const RESET_STORE: u64 = 0x8000_0000_0024_A838;
/// [OFW-4.93 lv2_kernel a:0x800000000024A83C] stw r0,4(r11).
pub(super) const STATE_STORE: u64 = 0x8000_0000_0024_A83C;
/// [OFW-4.93 lv2_kernel a:0x800000000024A840] lwz r9,4(r11).
const FLUSH_READ: u64 = 0x8000_0000_0024_A840;

/// The real register base of each 4.93 companion controller.
pub(super) fn bases() -> Vec<u64> {
    OHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .map(|c| MMIO_REAL_BASE + c.region)
        .collect()
}

pub(super) fn declared() -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    mem
}

/// Asks the memory for a store by the instruction at `pc`, then commits
/// it. Returns whether the memory accepted it.
pub(super) fn step(mem: &mut GuestMemory, real: u64, value: u32, pc: u64) -> bool {
    let accepted = mem.register_store_accepted(real, value, pc);
    if accepted {
        store(mem, real, value).unwrap();
    }
    accepted
}

#[test]
fn the_kernel_halt_lands_on_each_companion_controller() {
    let bases = bases();
    assert_eq!(bases.len(), 2);
    for base in bases {
        let mut mem = declared();
        let control = base + HC_CONTROL;
        assert!(step(
            &mut mem,
            base + HC_INTERRUPT_DISABLE,
            u32::MAX,
            DISABLE_STORE
        ));
        // The load reads each unknown bit as 0. The code clears the list
        // enables, bits 5:2, and writes ControlBulkServiceRatio back.
        assert_eq!(
            mem.register_read(control, CONTROL_READ).map(|r| r.0),
            Some(control)
        );
        assert!(step(&mut mem, control, 0, LIST_STORE), "{base:x}");
        let listed = mem.register_word(control).unwrap();
        assert_eq!(listed.known & 0x3F, 0x3C, "{base:x}");
        let reset = HC_COMMAND_STATUS_HCR;
        assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
        assert!(step(&mut mem, control, 0, STATE_STORE), "{base:x}");
        assert!(mem.register_read(control, FLUSH_READ).is_some());
        let word = mem.register_word(control).unwrap();
        // HCFS, the list bits and RWE are known; IR and RWC stay unknown.
        // [OHCI p:111 s:7.1.2] A software reset does not alter InterruptRouting or RemoteWakeupConnected.
        assert_eq!(word.known & 0x7FF, 0x4FF, "{base:x}");
        assert_eq!(word.value & HC_CONTROL_HCFS, HCFS_USB_RESET, "{base:x}");
        let enables = mem.register_word(base + HC_INTERRUPT_ENABLE).unwrap();
        assert_eq!(enables.known & HC_INTERRUPT_SOURCES, HC_INTERRUPT_SOURCES);
        assert_eq!(enables.value, 0);
    }
}

#[test]
fn the_list_store_before_the_interrupt_disable_is_refused() {
    let base = bases()[0];
    let mem = declared();
    assert!(!mem.register_store_accepted(base + HC_CONTROL, 0, LIST_STORE));
}

#[test]
fn the_usbreset_store_before_the_software_reset_is_refused() {
    let base = bases()[0];
    let mut mem = declared();
    assert!(step(
        &mut mem,
        base + HC_INTERRUPT_DISABLE,
        u32::MAX,
        DISABLE_STORE
    ));
    assert!(step(&mut mem, base + HC_CONTROL, 0, LIST_STORE));
    assert!(!mem.register_store_accepted(base + HC_CONTROL, 0, STATE_STORE));
}

#[test]
fn a_usbreset_store_by_an_undeclared_instruction_is_refused() {
    let base = bases()[0];
    let mut mem = declared();
    assert!(step(
        &mut mem,
        base + HC_INTERRUPT_DISABLE,
        u32::MAX,
        DISABLE_STORE
    ));
    assert!(step(&mut mem, base + HC_CONTROL, 0, LIST_STORE));
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(&mut mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(!mem.register_store_accepted(base + HC_CONTROL, 0, STATE_STORE + 4));
}
