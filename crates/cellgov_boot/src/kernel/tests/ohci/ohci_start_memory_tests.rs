//! The kernel's start store on a declared companion controller: the memory
//! takes it from its declared writer, and the controller then owns its
//! HCCA bytes.

use cellgov_mem::{DmaWindow, DmaWindowChange, GuestMemory};
use cellgov_ps3_abi::hw::ohci::{
    HC_COMMAND_STATUS, HC_COMMAND_STATUS_HCR, HC_CONTROL, HC_HCCA, HC_INTERRUPT_ENABLE,
    OHCI_CONTROLLERS, OHCI_START_STORES,
};

use super::ohci_declare_tests::{bases, declared, step, RESET_STORE, STATE_STORE};

/// The kernel's HcHCCA store [OFW-4.93 lv2_kernel a:0x800000000024EAE0].
const HCCA_STORE: u64 = 0x8000_0000_0024_EAE0;

/// The kernel's enable store [OFW-4.93 lv2_kernel a:0x800000000024ECC8].
const ENABLE_STORE: u64 = 0x8000_0000_0024_ECC8;

/// The word of the enable store: MIE, RHSC, UE, WDH and SO
/// [OFW-4.93 lv2_kernel a:0x800000000024ECAC-0x800000000024ECB8].
const SETUP_ENABLE: u32 = 0x8000_0053;

/// The kernel's start store [OFW-4.93 lv2_kernel a:0x800000000024ECD4].
const START_STORE: u64 = 0x8000_0000_0024_ECD4;

/// The bits that the kernel's ori sets in the loaded HcControl word before
/// the start [OFW-4.93 lv2_kernel a:0x800000000024ECD0].
const START_BITS: u32 = 0xBF;

/// The bus address of the HCCA. The window maps it to real address 0, and
/// the zeroed memory holds an interrupt table of empty lists.
pub(super) const HCCA_BUS: u32 = 0xC000_0000;

/// Maps the window of the 4.93 controller `index` of [`bases`] onto real
/// address 0, then makes the controller store its HCCA and its enables
/// after the software reset. Returns the controller's register base.
pub(super) fn prepare(mem: &mut GuestMemory, index: usize) -> u64 {
    prepare_at(mem, index, 0, 0x1000)
}

/// The DMA window of `length` bytes from [`HCCA_BUS`] to the real address
/// `real`, for the 4.93 controller `index` of [`bases`].
pub(super) fn window_at(index: usize, real: u64, length: u64) -> DmaWindow {
    let controller = OHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .nth(index)
        .unwrap();
    DmaWindow {
        bus: controller.bus,
        device: controller.device,
        bus_address: u64::from(HCCA_BUS),
        real,
        length,
    }
}

/// As [`prepare`], with the window of [`window_at`].
pub(super) fn prepare_at(mem: &mut GuestMemory, index: usize, real: u64, length: u64) -> u64 {
    let base = bases()[index];
    let window = window_at(index, real, length);
    mem.apply_dma_window_change(DmaWindowChange::Map(window))
        .unwrap();
    let reset = HC_COMMAND_STATUS_HCR;
    assert!(step(mem, base + HC_COMMAND_STATUS, reset, RESET_STORE));
    assert!(step(mem, base + HC_CONTROL, 0, STATE_STORE));
    assert!(step(mem, base + HC_HCCA, HCCA_BUS, HCCA_STORE));
    let enable = base + HC_INTERRUPT_ENABLE;
    assert!(step(mem, enable, SETUP_ENABLE, ENABLE_STORE));
    base
}

/// A declared memory whose first controller stores its HCCA and its
/// enables after the software reset, and whose window maps the HCCA.
fn before_start() -> (GuestMemory, u64) {
    let mut mem = declared();
    let base = prepare(&mut mem, 0);
    (mem, base)
}

/// Makes the prepared controller at register base `base` take the
/// kernel's start store, so the controller owns its HCCA bytes.
pub(super) fn start(mem: &mut GuestMemory, base: u64) {
    let control = base + HC_CONTROL;
    let operational = mem.register_word(control).unwrap().value | START_BITS;
    assert!(step(mem, control, operational, START_STORE));
}

/// A declared memory whose first controller took the kernel's start
/// store, so the controller owns its HCCA bytes. Returns the memory and
/// the controller's register base.
pub(super) fn started() -> (GuestMemory, u64) {
    let (mut mem, base) = before_start();
    start(&mut mem, base);
    (mem, base)
}

#[test]
fn the_start_store_is_the_declared_start_writer() {
    assert_eq!(OHCI_START_STORES.len(), 1);
    assert_eq!(OHCI_START_STORES[0].store, START_STORE);
    assert_eq!(OHCI_START_STORES[0].register, HC_CONTROL);
}

#[test]
fn the_memory_takes_the_kernel_start_and_the_controller_owns_its_hcca_bytes() {
    let (mut mem, base) = before_start();
    let control = base + HC_CONTROL;
    let operational = mem.register_word(control).unwrap().value | START_BITS;
    assert!(!mem.register_store_accepted(control, operational, START_STORE + 4));
    assert_eq!(mem.owned_in(0, 0x1000), None);
    assert!(step(&mut mem, control, operational, START_STORE));
    // [OHCI p:34 s:4.4.1] HccaFrameNumber is at 80h, and the 116 bytes reserved for HC end at FCh.
    assert_eq!(mem.owned_in(0, 0x80), None);
    assert_eq!(mem.owned_in(0x80, 1), Some((0x80, control)));
    assert_eq!(mem.owned_in(0xFB, 1), Some((0xFB, control)));
    assert_eq!(mem.owned_in(0xFC, 4), None);
}
