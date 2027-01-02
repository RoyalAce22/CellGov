//! A load of USBCMD or USBSTS after the controller start: the commit that
//! changes a walked DMA window ends the known bits that the walk record
//! supported, before any later store.

use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ehci::{USBCMD, USBSTS};

use super::ehci_setup_tests::store;
use super::ehci_start_tests::{before_start, registers, KERNEL_START, READ_BACK, WINDOW};

/// [EHCI p:20 s:2.3.1] Bit 0 of USBCMD is Run/Stop.
const RUN_STOP: u32 = 0x01;

/// [EHCI p:21 s:2.3.2] Bit 12 of USBSTS is HCHalted.
const HCHALTED: u32 = 0x1000;

/// [EHCI p:21 s:2.3.2] USBINT, USBERRINT and Host System Error: bits 0, 1 and 4 of USBSTS.
const WALKED: u32 = 0x13;

fn status_of(cmd: u64) -> u64 {
    cmd - USBCMD + USBSTS
}

/// A declared memory after the kernel's start store over a mapped window.
fn started() -> GuestMemory {
    let mut mem = before_start(true);
    let [cmd, _] = registers();
    store(&mut mem, cmd, KERNEL_START).unwrap();
    assert!(mem.register_read(cmd, READ_BACK).is_some());
    mem
}

#[test]
fn a_committed_write_into_the_walked_window_ends_run_stop_before_the_read_back() {
    let mut mem = started();
    let [cmd, _] = registers();
    // The overlay token of the first queue head that the start walked.
    let range = ByteRange::new(GuestAddr::new(WINDOW.real + 0x18), 4).unwrap();
    mem.apply_commit(range, &0x80u32.to_be_bytes()).unwrap();
    assert_eq!(mem.register_read(cmd, READ_BACK), None);
    let command = mem.register_word(cmd).unwrap();
    assert_eq!(command.known & RUN_STOP, 0);
    let status = mem.register_word(status_of(cmd)).unwrap();
    assert_eq!(status.known & (WALKED | HCHALTED), 0);
}

#[test]
fn an_unmap_of_the_walked_window_ends_run_stop_before_the_read_back() {
    let mut mem = started();
    let [cmd, _] = registers();
    mem.apply_dma_window_change(DmaWindowChange::Unmap {
        bus: WINDOW.bus,
        device: WINDOW.device,
        bus_address: WINDOW.bus_address,
        length: WINDOW.length,
    })
    .unwrap();
    assert_eq!(mem.register_read(cmd, READ_BACK), None);
}

#[test]
fn a_window_change_of_another_device_keeps_the_read_back() {
    let mut mem = started();
    let [cmd, _] = registers();
    let before = mem.register_word(status_of(cmd)).unwrap();
    assert_eq!(before.known & (WALKED | HCHALTED), WALKED | HCHALTED);
    let other = DmaWindow {
        device: WINDOW.device + 1,
        ..WINDOW
    };
    mem.apply_dma_window_change(DmaWindowChange::Map(other))
        .unwrap();
    assert!(mem.dma_windows().any(|w| *w == WINDOW));
    // This change ends the generation of a window of the other device.
    mem.apply_dma_window_change(DmaWindowChange::Unmap {
        bus: other.bus,
        device: other.device,
        bus_address: other.bus_address,
        length: other.length,
    })
    .unwrap();
    assert!(mem.dma_windows().any(|w| *w == WINDOW));
    assert!(mem.register_read(cmd, READ_BACK).is_some());
    assert_eq!(mem.register_word(status_of(cmd)), Some(before));
}
