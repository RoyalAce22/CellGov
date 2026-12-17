//! The protection word of the storage bus object, held to the console
//! capture of that word after boot.

use super::*;
use crate::lv1::storage_region::console_tests::{
    captured, device as device_object, read, words, STORAGE_BUS_GLOBAL,
};

/// The offset in a device object of its bus object
/// [OFW-4.93 lv1 a:0x25CAFC].
const BUS_OFFSET: u64 = 128;

/// The offset in the storage bus object of the protection word
/// [OFW-4.93 lv1 a:0x25CB00].
const PROTECTION_OFFSET: u64 = 3976;

#[test]
fn the_captured_protection_word_is_the_modelled_word() {
    let regions = captured();
    let delete = words(DELETE_REGION_CAPTURE, &["bus.tsv"]);
    let bus = read(&regions, STORAGE_BUS_GLOBAL);
    for id in [1, 3, 4] {
        let object = device_object(&regions, id);
        assert_eq!(read(&delete, object + BUS_OFFSET), bus, "device {id}");
    }
    assert_eq!(
        Some(read(&delete, bus + PROTECTION_OFFSET)),
        protection_word("4.93")
    );
    assert_eq!(delete.len(), 4, "bus.tsv holds only these words");
}
