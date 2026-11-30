//! USBCMD of a 4.93 kernel run: the controller start reads the
//! asynchronous schedule through the controller's DMA window.

use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ehci::{ASYNCLISTADDR, EHCI_CONTROLLERS, USBCMD};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::declare_device_mmio;
use super::ehci_setup_tests::store;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC8] stw r0,0(r10): the start store of 0x00020B29.
const START: u64 = 0x8000_0000_0024_5EC8;
pub(super) const KERNEL_START: u32 = 0x0002_0B29;

/// [OFW-4.93 lv2_kernel a:0x8000000000245ECC] lwz r9,0(r10): the load of USBCMD after the start.
pub(super) const READ_BACK: u64 = 0x8000_0000_0024_5ECC;

/// [OFW-4.93 lv2_kernel a:0x8000000000245ED4] stw r9,0(r10): the store of the loaded word with bit 4 set.
const WRITE_BACK: u64 = 0x8000_0000_0024_5ED4;

/// The window of the controller's schedule, over real address 0.
pub(super) const WINDOW: DmaWindow = DmaWindow {
    bus: 1,
    device: 1,
    bus_address: 0xC000_0000,
    real: 0,
    length: 0x1000,
};

pub(super) fn registers() -> [u64; 2] {
    let c = EHCI_CONTROLLERS
        .iter()
        .find(|c| c.firmware == "4.93")
        .expect("a 4.93 controller");
    let base = MMIO_REAL_BASE + c.region + c.operational;
    [base + USBCMD, base + ASYNCLISTADDR]
}

fn put(mem: &mut GuestMemory, real: u64, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// A declared memory after the kernel's reset and ASYNCLISTADDR store,
/// with a ring of 4 halted queue heads at real 0. `mapped` maps the
/// controller's window over them.
pub(super) fn before_start(mapped: bool) -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, "4.93").unwrap();
    for i in 0..4u32 {
        let at = u64::from(i) * 0x40;
        let next = WINDOW.bus_address as u32 + ((i + 1) % 4) * 0x40;
        put(&mut mem, at, next | 2);
        put(&mut mem, at + 0x18, 0x40);
    }
    if mapped {
        mem.apply_dma_window_change(DmaWindowChange::Map(WINDOW))
            .unwrap();
    }
    let [cmd, list] = registers();
    store(&mut mem, cmd, 0).unwrap();
    store(&mut mem, cmd, 2).unwrap();
    store(&mut mem, list, WINDOW.bus_address as u32).unwrap();
    mem
}

/// A memory after the kernel's start, and the real address of USBCMD.
fn started() -> (GuestMemory, u64) {
    let mut mem = before_start(true);
    let [cmd, _] = registers();
    assert!(mem.register_store_accepted(cmd, KERNEL_START, START));
    store(&mut mem, cmd, KERNEL_START).unwrap();
    (mem, cmd)
}

#[test]
fn the_kernels_start_lands_and_its_read_back_gets_the_running_word() {
    let (mem, cmd) = started();
    let (_, bytes) = mem.register_read(cmd, READ_BACK).expect("the read back");
    assert_eq!(bytes, 0x0002_0029u32.to_be_bytes());
}

#[test]
fn the_write_back_of_the_read_back_word_is_refused_with_no_frame_list_base() {
    let (mem, cmd) = started();
    assert!(!mem.register_store_accepted(cmd, 0x0002_0039, WRITE_BACK));
}

#[test]
fn the_start_with_no_dma_window_over_the_schedule_is_refused() {
    let mem = before_start(false);
    let [cmd, _] = registers();
    assert!(!mem.register_store_accepted(cmd, KERNEL_START, START));
}
