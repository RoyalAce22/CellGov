//! The volume held to the `lv2_fs_blksize` capture: the status that the
//! console gives for `/dev_flash` and for one file below it.

use super::support::{mount, sectors, tree, REGION};
use super::FlashVolume;

/// The probe whose console capture this file replays.
const PROBE: &str = "lv2_fs_blksize";

/// The captured file, by its path in the volume.
const FILE: &str = "sys/external/liblv2.sprx";

/// The capture's record `record`: r3, `st_mode`, and the low half of
/// `st_size`, which the probe reads into the high half of its word.
fn console(record: usize) -> [u64; 3] {
    let path = cellgov_micro_suite::required_capture!(PROBE, "observation.json");
    let observation = cellgov_compare::baseline::load(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let payload = &observation.memory_regions[0].data;
    assert_eq!(payload.len(), 8 * 32, "the payload");
    let word = |at: usize| {
        let at = 32 * record + 8 * at;
        u64::from_be_bytes(payload[at..at + 8].try_into().expect("8 bytes"))
    };
    [word(0), word(1), word(2) >> 32]
}

/// The mode that the kernel's status call gives for a file with `attribute`,
/// which has none of the bits 0x01, 0x02 and 0x10.
fn file_mode(attribute: u8) -> u64 {
    assert_eq!(attribute & 0x13, 0, "the attribute {attribute:#x}");
    // [OFW-4.93 lv2_kernel a:0x800000000016E99C-0x800000000016E9B0]
    let file = 0x8000;
    if attribute & 0x04 != 0 {
        // [OFW-4.93 lv2_kernel a:0x800000000016E9D4-0x800000000016E9FC]
        file | 0x1A4
    } else {
        // [OFW-4.93 lv2_kernel a:0x800000000016EAB4-0x800000000016EABC]
        file | 0x180
    }
}

#[test]
fn a_file_of_the_volume_has_the_mode_that_the_console_gives() {
    let root = tree([(FILE, &b"a file"[..])]);
    let volume = FlashVolume::of_tree(&root).unwrap();
    let entries = mount(&volume, REGION).entries();
    let file = entries.iter().find(|entry| entry.path == FILE).unwrap();
    let [status, mode, _] = console(3);
    assert_eq!(status, 0, "the console's status call");
    assert_eq!(file_mode(file.entry[11]), mode);
}

#[test]
fn the_root_directory_has_the_size_that_the_console_gives() {
    let root = tree([]);
    let boot = sectors(&FlashVolume::of_tree(&root).unwrap(), 0, 1);
    let entries = u64::from(u16::from_le_bytes([boot[17], boot[18]]));
    let cluster = u64::from(boot[13]) * 512;
    let [status, _, size] = console(4);
    assert_eq!(status, 0, "the console's status call");
    // [OFW-4.93 lv2_kernel a:0x800000000016EAD4-0x800000000016EAE0]
    assert_eq!(32 * entries / cluster * cluster, size);
}
