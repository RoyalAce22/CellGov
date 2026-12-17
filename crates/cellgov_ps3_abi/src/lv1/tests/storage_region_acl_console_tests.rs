//! The access entries of the regions of the storage devices, held to the
//! console capture of those entries after boot.

use std::collections::BTreeMap;

use super::*;
use crate::lv1::storage_region::console_tests::{
    device as device_object, read, region_objects, words, MANAGER_OFFSET,
};
use crate::lv1::storage_region::CREATE_REGION_CAPTURE;

/// The offset in a region object of its first access entry, and the
/// bytes of an entry [OFW-4.93 lv1 a:0x25D478-0x25D4A0].
const ACCESS_OFFSET: u64 = 88;
const ENTRY_BYTES: u64 = 24;

/// The offsets in an entry of its rights and of the doubleword whose
/// first byte is its used byte [OFW-4.93 lv1 a:0x25D490-0x25D4A8].
const RIGHTS_OFFSET: u64 = 8;
const USED_OFFSET: u64 = 16;

/// The access list of the region object at `object`.
fn captured_list(acl: &BTreeMap<u64, u64>, object: u64) -> AccessList {
    let mut list = [None; ACCESS_ENTRIES];
    for (index, slot) in (0u64..).zip(list.iter_mut()) {
        let entry = object + ACCESS_OFFSET + index * ENTRY_BYTES;
        if read(acl, entry + USED_OFFSET) >> 56 != 0 {
            *slot = Some(AccessEntry {
                laid: read(acl, entry),
                rights: read(acl, entry + RIGHTS_OFFSET),
            });
        }
    }
    list
}

#[test]
fn each_captured_access_list_is_the_modelled_list() {
    let regions = words(
        CREATE_REGION_CAPTURE,
        &["bus.tsv", "object.tsv", "manager.tsv", "region.tsv"],
    );
    let acl = words(REGION_ACL_CAPTURE, &["acl.tsv"]);
    let lists = region_access_lists("4.93").expect("the 4.93 access lists");
    assert_eq!(lists.devices.len(), 3);
    let mut objects = 0;
    for modelled in lists.devices {
        let manager = read(
            &regions,
            device_object(&regions, modelled.id) + MANAGER_OFFSET,
        );
        let captured: Vec<AccessList> = region_objects(&regions, manager)
            .into_iter()
            .map(|object| captured_list(&acl, object))
            .collect();
        objects += captured.len();
        assert_eq!(captured, modelled.regions, "device {}", modelled.id);
    }
    assert_eq!(objects, 15);
    let entry_words = objects * ACCESS_ENTRIES * 3;
    assert_eq!(acl.len(), entry_words, "acl.tsv holds only entry words");
}

/// The manager's function loads the region object at +24 of a zero head
/// for region 0 and the link at +8 for the others, and a load of 0 gives
/// the no-entry status [OFW-4.93 lv1 a:0x25B564-0x25B5A0].
#[test]
fn an_empty_region_list_gives_no_entry_where_lv1_loads_zero() {
    let empty = words(REGION_ACL_CAPTURE, &["empty_list.tsv"]);
    assert_eq!(empty.keys().copied().collect::<Vec<u64>>(), [8, 24]);
    let device = DeviceAccess {
        id: crate::lv1::storage::STORAGE_NOTIFICATION_DEVICE_ID,
        regions: &[],
    };
    for region in 0..=REGION_ID_MAX {
        let loaded = read(&empty, if region == 0 { 24 } else { 8 });
        assert_eq!(loaded, 0, "region {region}: the load");
        assert_eq!(
            region_acl(&device, region, 0),
            RegionAcl::Refused(REGION_ACL_NO_ENTRY_STATUS),
            "region {region}"
        );
    }
}
