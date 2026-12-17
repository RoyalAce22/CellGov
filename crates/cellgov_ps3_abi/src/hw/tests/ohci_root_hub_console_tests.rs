//! The Root Hub port counts of the companion controllers, held to the
//! console captures of the kernel's controller objects.

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::hw::device_register::DEVICE_REGISTER_CAPTURE;
use crate::lv1::device_bus::MMIO_REGIONS;

/// The doubleword that the kernel loads into r2
/// [OFW-4.93 lv2_kernel a:0x8000000000003000].
const TOC_WORD: u64 = 0x8000_0000_0000_3000;

/// The offset of the TOC slot that holds the address of the global
/// pointer to the controller manager
/// [OFW-4.93 lv2_kernel a:0x800000000024FF98].
const MANAGER_SLOT: u64 = 2944;

/// The class that the constructor at
/// [OFW-4.93 lv2_kernel a:0x800000000024B6FC] stores at +0
/// [OFW-4.93 lv2_kernel a:0x800000000024B798].
const ROOT_HUB_CLASS: u64 = 0x8000_0000_0036_38B0;

/// The USB hub descriptor type that the method stores at +9
/// [OFW-4.93 lv2_kernel a:0x800000000024EC70].
const HUB_DESCRIPTOR_TYPE: u64 = 0x29;

/// The doublewords of the files of each capture, by address. Both reads
/// of each doubleword agree, and a doubleword that two files hold has the
/// same value in each.
fn words() -> BTreeMap<u64, u64> {
    let files = [
        (OHCI_ROOT_HUB_CAPTURE, "manager.tsv", 2),
        (OHCI_ROOT_HUB_CAPTURE, "object.tsv", 5),
        (DEVICE_REGISTER_CAPTURE, "globals.tsv", 3),
        (DEVICE_REGISTER_CAPTURE, "devices.tsv", 2),
        (DEVICE_REGISTER_CAPTURE, "records.tsv", 6),
    ];
    let mut words = BTreeMap::new();
    let paths = files
        .iter()
        .map(|&(capture, file, _)| cellgov_micro_suite::required_peek!(capture, file))
        .collect::<Vec<_>>();
    for (path, (_, _, rows)) in paths.into_iter().zip(files) {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
        let mut lines = text.lines();
        let header = lines.next().expect("a header");
        assert_eq!(header, "address\treads\tagree\tdoubleword", "{name}");
        let hex = |text: &str| {
            u64::from_str_radix(text.trim_start_matches("0x"), 16)
                .unwrap_or_else(|e| panic!("{name}: {text}: {e}"))
        };
        let mut count = 0;
        for line in lines {
            let [address, reads, agree, value] = line.split('\t').collect::<Vec<_>>()[..] else {
                panic!("{name}: {line}");
            };
            assert_eq!((reads, agree), ("2", "yes"), "{name}: {line}");
            let value = hex(value);
            let held = *words.entry(hex(address)).or_insert(value);
            assert_eq!(held, value, "{name}: {line}");
            count += 1;
        }
        assert_eq!(count, rows, "{name}");
    }
    words
}

#[test]
fn the_device_1_root_hub_object_holds_the_port_count_in_both_copies() {
    let words = words();
    let at = |addr: u64| words[&addr];
    let manager = at(at(at(TOC_WORD) + MANAGER_SLOT));
    let object = at(manager + 16);
    assert_eq!(at(object), ROOT_HUB_CLASS);
    let record = at(at(object + 40) + 80);
    let region = at(record + 48);
    let device = MMIO_REGIONS
        .iter()
        .find(|r| r.firmware == "4.93" && r.bus == 1 && r.address == region)
        .unwrap_or_else(|| panic!("no region at 0x{region:x}"))
        .device;
    let [row] = OHCI_ROOT_HUB_PORTS else {
        panic!("{OHCI_ROOT_HUB_PORTS:?}");
    };
    assert_eq!((row.firmware, row.bus, row.device), ("4.93", 1, device));
    let descriptor = at(object + 8);
    assert_eq!((descriptor >> 48) & 0xFF, HUB_DESCRIPTOR_TYPE);
    // [OFW-4.93 lv2_kernel a:0x800000000024EC84] stb r11,2(r10) puts the
    // copy at +10; [OFW-4.93 lv2_kernel a:0x800000000024EC6C] stb
    // r0,48(r31) puts the byte at +48.
    let copies = [(descriptor >> 40) & 0xFF, at(object + 48) >> 56];
    assert_eq!(copies, [u64::from(row.ports); 2]);
}

#[test]
fn each_port_count_row_names_a_distinct_companion_controller_in_the_specified_range() {
    let keys = OHCI_ROOT_HUB_PORTS
        .iter()
        .map(|row| (row.firmware, row.bus, row.device))
        .collect::<BTreeSet<_>>();
    assert_eq!(
        keys.len(),
        OHCI_ROOT_HUB_PORTS.len(),
        "{OHCI_ROOT_HUB_PORTS:?}"
    );
    assert!(!OHCI_ROOT_HUB_PORTS.is_empty());
    for row in OHCI_ROOT_HUB_PORTS {
        let named = OHCI_CONTROLLERS
            .iter()
            .any(|c| (c.firmware, c.bus, c.device) == (row.firmware, row.bus, row.device));
        assert!(named, "{row:?}");
        // [OHCI p:124 s:7.4.1] The minimum number of ports is 1 and the maximum is 15.
        assert!((1..=15).contains(&row.ports), "{row:?}");
    }
}
