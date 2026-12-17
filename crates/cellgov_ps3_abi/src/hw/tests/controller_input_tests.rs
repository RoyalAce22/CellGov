use super::*;
use crate::hw::ehci::{EHCI_CONTROLLERS, EHCI_PORT_READERS};
use crate::hw::ohci::{OHCI_CONTROLLERS, OHCI_ENABLE_STORES};
use crate::lv1::call::{
    ALLOCATE_DEVICE_DMA_REGION, CONSTRUCT_IO_IRQ_OUTLET, MAP_DEVICE_DMA_REGION,
    MAP_DEVICE_MMIO_REGION, OPEN_DEVICE, READ_REPOSITORY_NODE,
};
use crate::lv1::device_bus::{
    mmio_region, GAME_OS_DMA_MAPPINGS, GAME_OS_DMA_REGIONS, GAME_OS_MMIO_MAPPINGS,
    OPEN_DEVICE_READ_DEVICES,
};
use crate::lv1::io_irq_outlet::GAME_OS_IO_IRQ_OUTLETS;
use crate::lv1::repository::{field, first_field, SecondValue, NODES};

/// The LV2 census of the 4.93 kernel's syscall table.
const LV2_CENSUS_493: &str = include_str!("../../../../../docs/reference/lv2/census/fw-4.93.tsv");

/// The census rows that `keep` selects.
fn rows(keep: impl Fn(&ControllerPathRow) -> bool) -> Vec<&'static ControllerPathRow> {
    CONTROLLER_PATH.iter().filter(|r| keep(r)).collect()
}

/// The v1 value of the repository node of bus `bus` at 4.93 whose last
/// three key words are `n`.
fn bus_value(bus: u64, n: [u64; 3]) -> Option<u64> {
    NODES
        .iter()
        .find(|node| {
            let key = &node.key;
            key.n1 == first_field(b"bus", bus)
                && [key.n2, key.n3, key.n4] == n
                && node.firmware.contains(&"4.93")
        })
        .map(|node| node.v1)
}

#[test]
fn each_syscall_handler_is_the_entry_of_the_kernels_syscall_table() {
    let syscalls = rows(|r| matches!(r.step, PathStep::Syscall { .. }));
    assert_eq!(syscalls.len(), 5);
    let mut numbers = Vec::new();
    for row in syscalls {
        let PathStep::Syscall { number, handler } = row.step else {
            unreachable!()
        };
        numbers.push(number);
        let line = format!("4.93\t{number}\timplemented\t0x{handler:016x}\tflat");
        assert!(
            LV2_CENSUS_493.lines().any(|l| l == line),
            "{row:?} is not in the census"
        );
    }
    numbers.sort_unstable();
    assert_eq!(numbers, [500, 502, 570, 572, 574]);
}

#[test]
fn each_run_observed_register_access_is_one_that_a_model_declares() {
    let accesses = rows(|r| {
        r.evidence == Evidence::RunObserved && matches!(r.step, PathStep::Register { .. })
    });
    assert_eq!(accesses.len(), 2);
    for row in accesses {
        let PathStep::Register {
            controller,
            register,
            instruction,
        } = row.step
        else {
            unreachable!()
        };
        let declared = match controller {
            HostController::Ehci => {
                register == crate::hw::ehci::PORTSC
                    && EHCI_PORT_READERS
                        .iter()
                        .any(|r| r.firmware == row.firmware && r.reader == instruction)
            }
            HostController::Ohci => OHCI_ENABLE_STORES.iter().any(|s| {
                s.firmware == row.firmware && s.register == register && s.store == instruction
            }),
        };
        assert!(declared, "{row:?}");
    }
}

#[test]
fn each_register_lies_in_the_region_of_each_controller_of_its_kind() {
    let accesses = rows(|r| matches!(r.step, PathStep::Register { .. }));
    assert_eq!(accesses.len(), 5);
    // [EHCI p:26 s:2.3.9] PORTSC of port 1 is at operational base + 44h.
    // [OHCI p:109 s:7] HcRhPortStatus[1] is at 54h, and HcInterruptEnable at 10h.
    let offsets: Vec<(HostController, u64)> = accesses
        .iter()
        .map(|row| match row.step {
            PathStep::Register {
                controller,
                register,
                ..
            } => (controller, register),
            _ => unreachable!(),
        })
        .collect();
    assert_eq!(
        offsets,
        [
            (HostController::Ehci, 0x44),
            (HostController::Ohci, 0x10),
            (HostController::Ohci, 0x54),
            (HostController::Ohci, 0x54),
            (HostController::Ohci, 0x54),
        ]
    );
    for row in accesses {
        let PathStep::Register {
            controller,
            register,
            ..
        } = row.step
        else {
            unreachable!()
        };
        let regions: Vec<(u64, u64, u64, u64)> = match controller {
            HostController::Ehci => EHCI_CONTROLLERS
                .iter()
                .filter(|c| c.firmware == row.firmware)
                .map(|c| (c.bus, c.device, c.region, c.operational + register))
                .collect(),
            HostController::Ohci => OHCI_CONTROLLERS
                .iter()
                .filter(|c| c.firmware == row.firmware)
                .map(|c| (c.bus, c.device, c.region, register))
                .collect(),
        };
        assert_eq!(regions.len(), 2, "{row:?}");
        for (bus, device, region, offset) in regions {
            let mmio = mmio_region(row.firmware, bus, device, region)
                .unwrap_or_else(|| panic!("no MMIO region for {row:?}"));
            assert!(offset + 4 <= mmio.size, "{row:?}");
        }
    }
}

#[test]
fn each_device_holds_one_controller_of_each_kind_and_is_a_usb_device() {
    let devices = rows(|r| matches!(r.step, PathStep::Device { .. }));
    assert_eq!(devices.len(), 2);
    for row in &devices {
        let PathStep::Device { bus, device } = row.step else {
            unreachable!()
        };
        let ehci = EHCI_CONTROLLERS
            .iter()
            .filter(|c| c.firmware == row.firmware && c.bus == bus && c.device == device)
            .count();
        let ohci = OHCI_CONTROLLERS
            .iter()
            .filter(|c| c.firmware == row.firmware && c.bus == bus && c.device == device)
            .count();
        assert_eq!((ehci, ohci), (1, 1), "{row:?}");
        // Linux `arch/powerpc/platforms/ps3/platform.h`: PS3_DEV_TYPE_SB_USB = 4.
        let device_type = [field(b"dev", device), field(b"type", 0), 0];
        assert_eq!(bus_value(bus, device_type), Some(4), "{row:?}");
    }
    for c in EHCI_CONTROLLERS.iter().filter(|c| c.firmware == "4.93") {
        assert!(
            devices.iter().any(|r| r.step
                == PathStep::Device {
                    bus: c.bus,
                    device: c.device
                }),
            "{c:?}"
        );
    }
}

#[test]
fn each_hypercall_has_a_record_for_both_controller_devices() {
    let calls = rows(|r| matches!(r.step, PathStep::Hypercall { .. }));
    assert_eq!(calls.len(), 6);
    let mut numbers = Vec::new();
    for row in calls {
        let PathStep::Hypercall { number } = row.step else {
            unreachable!()
        };
        numbers.push(number);
        for device in [1, 2] {
            let found = match number {
                READ_REPOSITORY_NODE => {
                    bus_value(1, [field(b"dev", device), field(b"type", 0), 0]).is_some()
                }
                OPEN_DEVICE => OPEN_DEVICE_READ_DEVICES.contains(&device),
                MAP_DEVICE_MMIO_REGION => GAME_OS_MMIO_MAPPINGS
                    .iter()
                    .any(|m| m.firmware == row.firmware && m.bus == 1 && m.device == device),
                ALLOCATE_DEVICE_DMA_REGION => GAME_OS_DMA_REGIONS
                    .iter()
                    .any(|m| m.firmware == row.firmware && m.bus == 1 && m.device == device),
                MAP_DEVICE_DMA_REGION => GAME_OS_DMA_MAPPINGS
                    .iter()
                    .any(|m| m.firmware == row.firmware && m.bus == 1 && m.device == device),
                CONSTRUCT_IO_IRQ_OUTLET => {
                    // Interrupt 1 of each device is its EHCI interrupt, of
                    // type 4, and interrupt 0 its OpenHCI interrupt, of
                    // type 3. At the XMB only device 1's OpenHCI interrupt
                    // also holds an outlet.
                    let has_outlet = |intr: u64, kind: u64| {
                        let n = [field(b"dev", device), field(b"intr", intr), 0];
                        let node = NODES
                            .iter()
                            .find(|node| {
                                node.key.n1 == first_field(b"bus", 1)
                                    && [node.key.n2, node.key.n3, node.key.n4] == n
                                    && node.firmware.contains(&"4.93")
                            })
                            .unwrap_or_else(|| {
                                panic!("no interrupt {intr} node of device {device}")
                            });
                        assert_eq!(node.v1, kind, "interrupt {intr} of device {device}");
                        let SecondValue::Given(id) = node.v2 else {
                            panic!("no id of interrupt {intr} of device {device}")
                        };
                        GAME_OS_IO_IRQ_OUTLETS.iter().any(|o| {
                            o.firmware == row.firmware
                                && o.outlets.iter().any(|x| x.interrupt == id)
                        })
                    };
                    assert_eq!(has_outlet(0, 3), device == 1, "device {device}");
                    has_outlet(1, 4)
                }
                other => panic!("no record check for hypercall {other}"),
            };
            assert!(found, "{row:?} device {device}");
        }
    }
    numbers.sort_unstable();
    numbers.dedup();
    assert_eq!(numbers.len(), 6);
}
