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

#[test]
fn the_runtime_samples_each_companion_line_at_its_repository_interrupt() {
    // The console capture records bus 1 interrupt 0 as ID 0x10 for device 1 and 0x11 for device 2
    // (`tests/micro/lv1/lv1_repository_bus`, `node.tsv`).
    // The model leaves MasterInterruptEnable unknown at kernel entry, so both request lines start unknown.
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

#[test]
fn the_runtime_samples_the_line_of_the_audio_device_that_the_gpu_memory_holds() {
    let mut mem = GuestMemory::new(0x1000);
    install_gpu_memory(&mut mem, "4.93").unwrap();
    let mut rt = Runtime::new(mem, Budget::new(1), 1);
    route_device_lines(&mut rt, "3.70").unwrap();
    // No transfer ended, so the device requests nothing.
    assert_eq!(
        rt.hypervisor().device_lines().sample(rt.memory()),
        vec![(GPU_AUDIO_INTERRUPT, Line::Low)]
    );
}

#[test]
fn a_firmware_with_no_companion_controller_routes_no_line_in_the_runtime() {
    let mut rt = runtime_declared("3.70");
    route_device_lines(&mut rt, "3.70").unwrap();
    assert!(rt.hypervisor().device_lines().is_empty());
}
