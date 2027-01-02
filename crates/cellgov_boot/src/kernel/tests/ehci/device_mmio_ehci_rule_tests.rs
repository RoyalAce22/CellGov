//! The register rule of each EHCI controller row: a row past the length
//! of the rule array gets the rule of its device, and a row with no rule
//! gets a refusal.

use cellgov_mem::{ByteRange, DmaWindow, DmaWindowChange, GuestAddr, GuestMemory, RegisterWord};
use cellgov_ps3_abi::hw::ehci::{EhciController, ASYNCLISTADDR, USBCMD, USBINTR, USBSTS};
use cellgov_ps3_abi::lv1::device_bus::{MmioDeviceIndex, MMIO_REAL_BASE};

use super::ehci_setup_tests::store;
use super::ehci_start_tests::{KERNEL_START, WINDOW};
use super::*;

/// [OFW-4.93 lv2_kernel a:0x8000000000245EC8] stw r0,0(r10): the start store.
const START: u64 = 0x8000_0000_0024_5EC8;

/// A firmware at which no shipped EHCI controller is.
const OTHER: &str = "another firmware";

/// The 4.93 EHCI controller of device 1 of bus 1 in the shipped table.
fn shipped_controller() -> EhciController {
    *SHIPPED
        .controllers
        .iter()
        .find(|c| (c.firmware, c.bus, c.device) == ("4.93", 1, 1))
        .expect("the 4.93 controller of device 1")
}

#[test]
fn a_4_93_controller_row_past_the_rule_array_gets_the_rule_of_its_device() {
    let first = shipped_controller();
    let extra = EhciController {
        operational: first.operational + 0x1000,
        ..first
    };
    let mut controllers = SHIPPED.controllers.to_vec();
    controllers.push(extra);
    assert!(controllers.len() > SHIPPED.controllers.len());
    let tables = MmioTables {
        controllers: &controllers,
        ..SHIPPED
    };
    let mut mem = GuestMemory::new(0x1000);
    declare_from(&mut mem, tables, "4.93").unwrap();
    for c in controllers {
        let base = MMIO_REAL_BASE + c.region + c.operational;
        for offset in [USBCMD, USBSTS] {
            assert_eq!(
                mem.register_word(base + offset),
                Some(RegisterWord::UNKNOWN),
                "{c:?} 0x{offset:x}"
            );
        }
        store(&mut mem, base + USBINTR, 0).unwrap();
        assert_eq!(
            mem.register_word(base + USBINTR),
            Some(RegisterWord::known(0)),
            "{c:?}"
        );
    }
}

fn put(mem: &mut GuestMemory, real: u64, value: u32) {
    let range = ByteRange::new(GuestAddr::new(real), 4).unwrap();
    mem.apply_commit(range, &value.to_be_bytes()).unwrap();
}

/// A memory declared with `tables`, with a ring of 4 halted queue heads at
/// real 0 under a window of device `device`, and the controller whose
/// operational registers are at `base` reset, with the ring as its
/// asynchronous list.
fn before_start(tables: MmioTables<'_>, base: u64, device: u64) -> GuestMemory {
    let mut mem = GuestMemory::new(0x1000);
    declare_from(&mut mem, tables, "4.93").unwrap();
    for i in 0..4u32 {
        let at = u64::from(i) * 0x40;
        let next = WINDOW.bus_address as u32 + ((i + 1) % 4) * 0x40;
        put(&mut mem, at, next | 2);
        put(&mut mem, at + 0x18, 0x40);
    }
    mem.apply_dma_window_change(DmaWindowChange::Map(DmaWindow { device, ..WINDOW }))
        .unwrap();
    store(&mut mem, base + USBCMD, 0).unwrap();
    store(&mut mem, base + USBCMD, 2).unwrap();
    store(&mut mem, base + ASYNCLISTADDR, WINDOW.bus_address as u32).unwrap();
    mem
}

#[test]
fn a_controller_row_past_the_rule_array_reads_the_windows_of_its_device() {
    let first = shipped_controller();
    let extra = EhciController {
        operational: first.operational + 0x1000,
        ..first
    };
    let mut controllers = SHIPPED.controllers.to_vec();
    controllers.push(extra);
    let tables = MmioTables {
        controllers: &controllers,
        ..SHIPPED
    };
    let base = MMIO_REAL_BASE + extra.region + extra.operational;
    assert_eq!(WINDOW.device, extra.device);
    for (device, lands) in [(extra.device, true), (2, false)] {
        let mem = before_start(tables, base, device);
        assert_eq!(
            mem.register_store_accepted(base + USBCMD, KERNEL_START, START),
            lands,
            "window of device {device}"
        );
    }
}

#[test]
fn a_controller_at_a_firmware_with_no_rule_gets_the_no_rule_refusal_and_declares_nothing() {
    let regions: Vec<MmioRegion> = SHIPPED
        .regions
        .iter()
        .filter(|r| r.firmware == "4.93")
        .map(|r| MmioRegion {
            firmware: OTHER,
            ..*r
        })
        .collect();
    let indexes: Vec<MmioDeviceIndex> = SHIPPED
        .indexes
        .iter()
        .filter(|i| i.firmware == "4.93")
        .map(|i| MmioDeviceIndex {
            firmware: OTHER,
            ..*i
        })
        .collect();
    let shipped = shipped_controller();
    let controllers = [EhciController {
        firmware: OTHER,
        ..shipped
    }];
    let tables = MmioTables {
        regions: &regions,
        indexes: &indexes,
        reads: &[],
        controllers: &controllers,
        ohci: &[],
    };
    assert!(!regions.is_empty());
    assert!(regions_of(tables, OTHER).all(|r| r.is_ok()));
    let mut mem = GuestMemory::new(0x1000);
    assert_eq!(
        declare_from(&mut mem, tables, OTHER),
        Err(DeviceMmioError::NoEhciRule {
            firmware: OTHER.to_owned(),
            bus: shipped.bus,
            device: shipped.device,
        })
    );
    assert_eq!(mem.unmodelled_spans(), &[] as &[(u64, u64)]);
}
