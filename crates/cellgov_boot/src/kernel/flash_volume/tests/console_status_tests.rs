//! The volumes held to the `lv2_flash_status` capture: the status that the
//! console gives for `/dev_flash` and `/dev_flash3`, and for directories and
//! files below them.

use super::support::{mount, sectors, tree, REGION, REGION_4};
use super::FlashVolume;

/// The probe whose console capture this file replays.
const PROBE: &str = "lv2_flash_status";

/// The captured paths of `/dev_flash`, with the record of each.
const DEV_FLASH: [(usize, &str); 6] = [
    (0, "sys/external/liblv2.sprx"),
    (2, "sys"),
    (3, "sys/external"),
    (4, "vsh"),
    (5, "vsh/module"),
    (6, "data"),
];

/// The captured paths of `/dev_flash3`, with the record of each.
const DEV_FLASH3: [(usize, &str); 4] = [
    (8, "data-revoke"),
    (9, "data-revoke/crl"),
    (10, "data-revoke/crl/CRL1"),
    (11, "data-revoke/drl/DRL1"),
];

/// The status in one record of the capture.
#[derive(Debug, PartialEq, Eq)]
struct Status {
    mode: u32,
    owner: u32,
    group: u32,
}

/// The status and the size in the capture's record `record`.
fn console(record: usize) -> (Status, u64) {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let payload = &observation.memory_regions[0].data;
    assert_eq!(payload.len(), 12 * 32, "the payload");
    let word = |at: usize| {
        let at = 32 * record + 8 * at;
        u64::from_be_bytes(payload[at..at + 8].try_into().expect("8 bytes"))
    };
    assert_eq!(word(0), 0, "the status call of record {record}");
    let status = Status {
        mode: (word(1) >> 32) as u32,
        owner: word(1) as u32,
        group: (word(2) >> 32) as u32,
    };
    (status, word(3))
}

/// The status that the kernel's call gives for an entry with `attribute`,
/// which does not have the bit 0x01.
fn status_of(attribute: u8) -> Status {
    assert_eq!(attribute & 0x01, 0, "the attribute {attribute:#x}");
    // [OFW-4.93 lv2_kernel a:0x800000000016E618-0x800000000016E624]
    // [OFW-4.93 lv2_kernel a:0x800000000016E99C-0x800000000016E9B0]
    let kind = if attribute & 0x10 != 0 {
        0x4049
    } else {
        0x8000
    };
    let (access, owner) = match attribute & 0x06 {
        // [OFW-4.93 lv2_kernel a:0x800000000016E9C4-0x800000000016E9FC]
        0x04 => (0x1A4, 0),
        // [OFW-4.93 lv2_kernel a:0x800000000016E9C4-0x800000000016E9E0]
        // [OFW-4.93 lv2_kernel a:0x800000000016EAA8-0x800000000016EABC]
        0x06 => (0x180, 0),
        // [OFW-4.93 lv2_kernel a:0x800000000016E640-0x800000000016E65C]
        // [OFW-4.93 lv2_kernel a:0x800000000016EAB4-0x800000000016EABC]
        _ => (0x180, u32::MAX),
    };
    Status {
        mode: kind | access,
        owner,
        group: owner,
    }
}

#[test]
fn each_captured_entry_has_the_attribute_of_the_status_that_the_console_gives() {
    let root = tree([
        ("sys/external/liblv2.sprx", &b"a file"[..]),
        ("vsh/module/a", b"a"),
        ("data/a", b"a"),
        ("data-revoke/crl/CRL1", b"a"),
        ("data-revoke/drl/DRL1", b"a"),
    ]);
    let dev_flash = FlashVolume::of_tree(&root).unwrap();
    let dev_flash3 = FlashVolume::of_dev_flash3_tree(&root).unwrap();
    for (volume, region, captured) in [
        (&dev_flash, REGION, &DEV_FLASH[..]),
        (&dev_flash3, REGION_4, &DEV_FLASH3[..]),
    ] {
        let entries = mount(volume, region).entries();
        for &(record, path) in captured {
            let entry = entries.iter().find(|entry| entry.path == path).unwrap();
            let attribute = entry.entry[11];
            assert_eq!(status_of(attribute), console(record).0, "{path}");
            // The status does not show these bits. The directory writer sets
            // 0x20 in a file, and none of them in a directory.
            // [OFW-4.93 lv2_kernel a:0x800000000017BF70-0x800000000017BFC4]
            // [OFW-4.93 lv2_kernel a:0x800000000017CA5C-0x800000000017CAAC]
            let unseen = if entry.content.is_some() { 0x20 } else { 0 };
            assert_eq!(attribute & 0xE8, unseen, "{path}");
        }
    }
}

#[test]
fn each_root_directory_has_the_size_that_the_console_gives() {
    let root = tree([("a", &b"a"[..])]);
    let dev_flash = FlashVolume::of_tree(&root).unwrap();
    let dev_flash3 = FlashVolume::of_dev_flash3_tree(&root).unwrap();
    for (volume, record) in [(&dev_flash, 1), (&dev_flash3, 7)] {
        let boot = sectors(volume, 0, 1);
        let entries = u64::from(u16::from_le_bytes([boot[17], boot[18]]));
        let cluster = u64::from(boot[13]) * 512;
        // [OFW-4.93 lv2_kernel a:0x800000000016EAD4-0x800000000016EAE0]
        let size = 32 * entries / cluster * cluster;
        assert_eq!(size, console(record).1, "record {record}");
    }
}
