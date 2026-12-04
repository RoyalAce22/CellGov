//! The route of each companion controller's request line that a kernel run
//! sets in the runtime before its first step.

use cellgov_mem::Line;
use cellgov_ps3_abi::hw::ohci::{HC_CONTROL, OHCI_CONTROLLERS};
use cellgov_ps3_abi::lv1::device_bus::MMIO_REAL_BASE;

use super::*;

/// A runtime over the declared device MMIO of `firmware`.
fn runtime_declared(firmware: &str) -> Runtime {
    let mut mem = GuestMemory::new(0x1000);
    declare_device_mmio(&mut mem, firmware).unwrap();
    Runtime::new(mem, Budget::new(1), 1)
}

/// The console's repository gives interrupt 0 of device 1 of bus 1 the id
/// 0x10, and interrupt 0 of device 2 the id 0x11
/// (`tests/micro/lv1/lv1_repository_bus`, `node.tsv`). No source gives
/// MasterInterruptEnable when the kernel starts, so each line is unknown.
#[test]
fn the_runtime_samples_each_companion_line_at_its_repository_interrupt() {
    let controllers: Vec<_> = OHCI_CONTROLLERS
        .iter()
        .filter(|c| c.firmware == "4.93")
        .collect();
    assert_eq!(controllers.len(), 2);
    let mut rt = runtime_declared("4.93");
    assert!(rt.hypervisor().device_lines().is_empty());
    route_device_lines(&mut rt, "4.93").unwrap();
    assert_eq!(
        rt.hypervisor().device_lines().sample(rt.memory()),
        vec![(0x10, Line::Unknown), (0x11, Line::Unknown)]
    );
    for (controller, interrupt) in controllers.iter().zip([0x10, 0x11]) {
        let base = MMIO_REAL_BASE + controller.region + HC_CONTROL;
        assert!(
            rt.memory()
                .register_lines()
                .iter()
                .any(|&(at, _)| at == base),
            "{base:#x}"
        );
        assert_eq!(
            rt.hypervisor()
                .device_lines()
                .line_of(interrupt, rt.memory()),
            Some(Line::Unknown),
            "{interrupt:#x}"
        );
    }
}

/// No firmware other than 4.93 has a companion controller.
#[test]
fn a_firmware_with_no_companion_controller_routes_no_line_in_the_runtime() {
    let mut rt = runtime_declared("3.70");
    route_device_lines(&mut rt, "3.70").unwrap();
    assert!(rt.hypervisor().device_lines().is_empty());
}
