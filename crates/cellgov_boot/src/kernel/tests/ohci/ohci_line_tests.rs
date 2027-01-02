//! The line of each OpenHCI companion controller's register file, and the
//! device interrupt id that the run routes it to.

use cellgov_mem::Line;
use cellgov_ps3_abi::hw::ohci::{HC_CONTROL, HC_INTERRUPT_DISABLE};

use super::device_interrupt_routes;
use super::ohci_declare_tests::{bases, declared, step, DISABLE_STORE};

#[test]
fn each_companion_line_is_routed_from_its_lowest_register_to_its_repository_interrupt() {
    // `tests/micro/lv1/lv1_repository_bus` (`node.tsv`) gives these interrupt IDs
    // for devices 1 and 2 on bus 1.
    let bases = bases();
    assert_eq!(bases.len(), 2);
    let expected = vec![(bases[0] + HC_CONTROL, 0x10), (bases[1] + HC_CONTROL, 0x11)];
    assert_eq!(device_interrupt_routes("4.93").unwrap(), expected);
}

#[test]
fn a_firmware_with_no_companion_controller_routes_no_line() {
    assert_eq!(device_interrupt_routes("3.70").unwrap(), Vec::new());
}

#[test]
fn the_interrupt_disable_store_makes_its_controller_s_line_low() {
    // The initial `MasterInterruptEnable` bit is unknown.
    // The store clears all defined enable bits.
    let bases = bases();
    assert_eq!(bases.len(), 2);
    let mut mem = declared();
    let unknown: Vec<(u64, Line)> = bases
        .iter()
        .map(|&base| (base + HC_CONTROL, Line::Unknown))
        .collect();
    assert_eq!(mem.register_lines(), unknown);
    let disable = bases[0] + HC_INTERRUPT_DISABLE;
    assert!(step(&mut mem, disable, u32::MAX, DISABLE_STORE));
    let after = vec![
        (bases[0] + HC_CONTROL, Line::Low),
        (bases[1] + HC_CONTROL, Line::Unknown),
    ];
    assert_eq!(mem.register_lines(), after);
}
