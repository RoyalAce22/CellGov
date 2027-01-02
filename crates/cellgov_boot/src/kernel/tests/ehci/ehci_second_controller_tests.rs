//! The controller of device 2 of bus 1 at 4.93: its rule reads the
//! asynchronous schedule through the DMA windows of device 2 only.

use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ehci::{ASYNCLISTADDR, EHCI_CONTROLLERS, USBCMD};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::declare_device_mmio;
use super::ehci_setup_tests::store;
use super::ehci_start_tests::{KERNEL_START, WINDOW};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC8] stw r0,0(r10): the start store.
const START: u64 = 0x8000_0000_0024_5EC8;

/// The real address of USBCMD and ASYNCLISTADDR of the 4.93 controller of
/// device 2.
fn registers() -> [u64; 2] {
    let c = EHCI_CONTROLLERS
        .iter()
        .find(|c| (c.firmware, c.bus, c.device) == ("4.93", 1, 2))
        .expect("the 4.93 controller of device 2");
    let base = MMIO_REAL_BASE + c.region + c.operational;
    [base + USBCMD, base + ASYNCLISTADDR]
}

fn put(mem: &mut GuestMemory, real: u64, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// A declared memory after the reset and ASYNCLISTADDR store of the
/// controller of device 2, with a ring of 4 halted queue heads at real 0
/// and `window` mapped over them.
fn before_start(window: DmaWindow) -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    for i in 0..4u32 {
        let at = u64::from(i) * 0x40;
        let next = window.bus_address as u32 + ((i + 1) % 4) * 0x40;
        put(&mut mem, at, next | 2);
        put(&mut mem, at + 0x18, 0x40);
    }
    mem.apply_dma_window_change(DmaWindowChange::Map(window))
        .unwrap();
    let [cmd, list] = registers();
    store(&mut mem, cmd, 0).unwrap();
    store(&mut mem, cmd, 2).unwrap();
    store(&mut mem, list, window.bus_address as u32).unwrap();
    mem
}

#[test]
fn the_device_2_start_lands_through_a_window_of_device_2() {
    let mem = before_start(DmaWindow {
        device: 2,
        ..WINDOW
    });
    let [cmd, _] = registers();
    assert!(mem.register_store_accepted(cmd, KERNEL_START, START));
}

#[test]
fn the_device_2_start_with_the_schedule_only_in_a_window_of_device_1_is_refused() {
    assert_eq!(WINDOW.device, 1);
    let mem = before_start(WINDOW);
    let [cmd, _] = registers();
    assert!(!mem.register_store_accepted(cmd, KERNEL_START, START));
}
