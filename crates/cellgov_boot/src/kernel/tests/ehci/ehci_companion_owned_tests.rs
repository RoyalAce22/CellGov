//! The walks of an EHCI controller against the HCCA bytes of the running
//! OHCI companion of its device. The memory refuses a store whose walk
//! reads a byte that the companion owns.

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::ehci::{LINK_TERMINATE, PERIODICLISTBASE, USBCMD};

use super::ehci_setup_tests::store;
use super::ehci_start_tests::{registers, KERNEL_START, WINDOW};
use super::ohci_declare_tests::step;
use super::ohci_start_memory_tests::{prepare_at, start};

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC8] stw r0,0(r10): the start store.
const START: u64 = 0x8000_0000_0024_5EC8;

/// [OFW-4.93 lv2_kernel a:0x8000000000245ED4] stw r9,0(r10): the store of the loaded USBCMD word with bit 4 set.
const WRITE_BACK: u64 = 0x8000_0000_0024_5ED4;

/// [OFW-4.93 lv2_kernel a:0x8000000000245ECC-0x8000000000245ED4] The kernel's start word as it loads back, with Periodic Schedule Enable set.
const KERNEL_ENABLE: u32 = 0x0002_0039;

/// The bytes of the memory, and of the window that the two controllers
/// of the device share. Real address 0 holds the companion's HCCA.
const MEMORY: u64 = 0x2000;

/// The queue head of the asynchronous schedule of the periodic case.
const RING: u64 = 0x1800;

/// [EHCI p:19 s:2.3.1] Frame List Size 10b: the kernel's list of 256 entries.
const ENTRIES: u64 = 256;

fn put(mem: &mut GuestMemory, real: u64, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

fn bus(real: u64) -> u32 {
    (WINDOW.bus_address + real) as u32
}

/// A declared memory with a halted queue head at the real address `qh`
/// that links to itself. When `frame_list` is a real address, a frame
/// list of terminating entries starts there. The OHCI companion of the
/// EHCI controller of [`registers`] runs with its HCCA at real address 0.
/// The function halts the EHCI controller with ASYNCLISTADDR at the queue
/// head.
fn companion_running(qh: u64, frame_list: Option<u64>) -> GuestMemory {
    let mut mem = GuestMemory::new(MEMORY as usize);
    super::declare_device_mmio(&mut mem, "4.93").unwrap();
    if let Some(list) = frame_list {
        for entry in 0..ENTRIES {
            put(&mut mem, list + entry * 4, LINK_TERMINATE);
        }
    }
    put(&mut mem, qh, bus(qh) | 2);
    put(&mut mem, qh + 0x18, 0x40);
    let companion = prepare_at(&mut mem, 0, 0, MEMORY);
    start(&mut mem, companion);
    let [cmd, list] = registers();
    store(&mut mem, cmd, 0).unwrap();
    store(&mut mem, cmd, 2).unwrap();
    store(&mut mem, list, bus(qh)).unwrap();
    mem
}

#[test]
fn a_start_whose_queue_head_holds_a_byte_the_companion_owns_is_refused() {
    // [OHCI p:34 s:4.4.1] the companion owns 80h to FCh of its HCCA.
    // [OHCI p:35 s:4.4.2.2] At each frame the companion writes HccaFrameNumber, so a word there does not stay as the walk read it.
    // [EHCI p:47 s:3.6.1] A link holds bits 31:5 of a 32-byte aligned object, so each queue head here starts on 32 bytes.
    for (qh, accepted) in [(0x80, false), (0xE0, false), (0x100, true)] {
        let mut mem = companion_running(qh, None);
        let [cmd, _] = registers();
        assert_eq!(
            step(&mut mem, cmd, KERNEL_START, START),
            accepted,
            "queue head {qh:#x}"
        );
    }
}

#[test]
fn a_periodic_enable_whose_frame_list_holds_a_byte_the_companion_owns_is_refused() {
    for (list, accepted) in [(0, false), (0x1000, true)] {
        let mut mem = companion_running(RING, Some(list));
        let [cmd, _] = registers();
        assert!(step(&mut mem, cmd, KERNEL_START, START), "list {list:#x}");
        store(&mut mem, cmd - USBCMD + PERIODICLISTBASE, bus(list)).unwrap();
        assert_eq!(
            step(&mut mem, cmd, KERNEL_ENABLE, WRITE_BACK),
            accepted,
            "list {list:#x}"
        );
    }
}
