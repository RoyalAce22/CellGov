//! The lv1 state that decides the checks of `storage_create_region`,
//! held to the console capture of that state after boot.

use std::collections::BTreeMap;

use super::*;
use crate::lv1::partition::LPAR_ID_GAME_OS;
use crate::lv1::repository::{field, first_field};
use crate::lv1::storage_command::CONTROLLER_QUERY_CAPTURE;
use crate::lv1::storage_registration::registration;

/// The TOC slot that the policy check loads G from: r2 + 120
/// [OFW-4.93 lv1 a:0x31D7B0], with lv1's TOC at 0x35A038.
const POLICY_TOC_SLOT: u64 = 0x35_A0B0;

/// The offset in the policy table of the entry pointer of index 0
/// [OFW-4.93 lv1 a:0x31D434-0x31D43C].
const ENTRY_POINTERS_OFFSET: u64 = 16;

/// The bytes of a policy record [OFW-4.93 lv1 a:0x31D4A0].
const RECORD_BYTES: u64 = 32;

/// The global that holds the storage bus object
/// [OFW-4.93 lv1 a:0x3544C8-0x3544CC].
pub(crate) const STORAGE_BUS_GLOBAL: u64 = 0x36_8388;

/// The offset in the storage bus object of device 0's object pointer
/// [OFW-4.93 lv1 a:0x251AAC-0x251AB0].
const DEVICES_OFFSET: u64 = 3816;

/// The offset in a device object of its region manager pointer
/// [OFW-4.93 lv1 a:0x254AE4].
pub(crate) const MANAGER_OFFSET: u64 = 144;

/// The offset in a device object of its block size
/// [OFW-4.93 lv1 a:0x25C5AC].
const BLOCK_SIZE_OFFSET: u64 = 3464;

/// The offsets in a manager of its device pointer, of the free list's
/// count and of the region list's head and count
/// [OFW-4.93 lv1 a:0x25C598] [OFW-4.93 lv1 a:0x25C648-0x25C65C]
/// [OFW-4.93 lv1 a:0x25C5E0] [OFW-4.93 lv1 a:0x25C9D0-0x25C9E4].
const MANAGER_DEVICE_OFFSET: u64 = 8;
const FREE_COUNT_OFFSET: u64 = 2280;
const LIST_HEAD_OFFSET: u64 = 2288;
const LIST_COUNT_OFFSET: u64 = 2304;

/// The offsets in a region object of its next link, its owner, its start
/// and its size [OFW-4.93 lv1 a:0x25D5FC-0x25D634].
const NEXT_OFFSET: u64 = 8;
const OWNER_OFFSET: u64 = 24;
const START_OFFSET: u64 = 64;
const SIZE_OFFSET: u64 = 72;

/// The offset in device 3's object of the byte that slot 42 tests
/// [OFW-4.93 lv1 a:0x26D9E8].
const DEVICE_3_BYTE_OFFSET: u64 = 7904;

/// The method table of each device of the bus table: see the device
/// open capture.
const METHOD_TABLES: [(u64, u64); 5] = [
    (0, 0x35_E518),
    (1, 0x35_E6E8),
    (2, 0x35_E370),
    (3, 0x35_E1C8),
    (4, 0x35_DFF8),
];

/// Each word of the files `names` of `capture`, by address.
///
/// # Panics
///
/// Panics on a malformed file, on two reads that disagree, or on two
/// files that give one address different values.
pub(crate) fn words(capture: &str, names: &[&str]) -> BTreeMap<u64, u64> {
    let mut words = BTreeMap::new();
    for name in names {
        let path = cellgov_micro_suite::required_peek!(capture, name);
        let file = path.display().to_string();
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        let mut lines = text.lines();
        let header = lines.next();
        assert!(
            matches!(
                header,
                Some("address\treads\tagree\tdoubleword" | "address\treads\tagree\tbyte")
            ),
            "{file}: header {header:?}"
        );
        for line in lines {
            let row: Vec<&str> = line.split('\t').collect();
            assert_eq!(row.len(), 4, "{file}: {line}");
            assert_eq!(row[1..3], ["2", "yes"], "{file}: {line}");
            let (address, value) = (hex(row[0]), hex(row[3]));
            let old = words.insert(address, value);
            assert!(old.is_none_or(|old| old == value), "{file}: {line}");
        }
    }
    words
}

fn hex(cell: &str) -> u64 {
    let digits = cell
        .strip_prefix("0x")
        .unwrap_or_else(|| panic!("{cell} is not 0x hex"));
    u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// Every word of [`CREATE_REGION_CAPTURE`].
pub(crate) fn captured() -> BTreeMap<u64, u64> {
    words(
        CREATE_REGION_CAPTURE,
        &[
            "pointer.tsv",
            "table.tsv",
            "entry.tsv",
            "records.tsv",
            "bus.tsv",
            "object.tsv",
            "byte.tsv",
            "manager.tsv",
            "region.tsv",
        ],
    )
}

/// The word at `address`.
pub(crate) fn read(words: &BTreeMap<u64, u64>, address: u64) -> u64 {
    *words
        .get(&address)
        .unwrap_or_else(|| panic!("no captured word at {address:#x}"))
}

/// v1 of lpar 1's `ss.laid` node for the game OS partition, from the
/// capture of the controller query.
///
/// The node holds its four key words at +64 and v1 at +104
/// [OFW-4.93 lv1 a:0x2E3E2C-0x2E3E34].
fn game_os_laid() -> u64 {
    let laid = words(CONTROLLER_QUERY_CAPTURE, &["laid.tsv"]);
    let key = [first_field(b"ss", 0), field(b"laid", 0), LPAR_ID_GAME_OS, 0];
    let node = laid
        .keys()
        .map(|&address| address - 64)
        .find(|&node| {
            [64, 72, 80, 88].map(|offset| laid.get(&(node + offset)).copied()) == key.map(Some)
        })
        .expect("the game OS partition's ss.laid node");
    read(&laid, node + 104)
}

/// The object of device `id`.
pub(crate) fn device(words: &BTreeMap<u64, u64>, id: u64) -> u64 {
    let bus = read(words, STORAGE_BUS_GLOBAL);
    read(words, bus + DEVICES_OFFSET + 8 * id)
}

/// The region objects of the list of the manager at `manager`, in list
/// order.
pub(crate) fn region_objects(words: &BTreeMap<u64, u64>, manager: u64) -> Vec<u64> {
    let count = read(words, manager + LIST_COUNT_OFFSET);
    let mut objects = Vec::new();
    let mut node = read(words, manager + LIST_HEAD_OFFSET);
    for _ in 0..count {
        objects.push(read(words, node + OWNER_OFFSET));
        node = read(words, node + NEXT_OFFSET);
    }
    assert_eq!(node, 0, "the list ends after {count} regions");
    objects
}

/// The regions of the list of the manager at `manager`, in list order.
fn listed_regions(words: &BTreeMap<u64, u64>, manager: u64) -> Vec<ManagedRegion> {
    region_objects(words, manager)
        .into_iter()
        .map(|object| ManagedRegion {
            start: read(words, object + START_OFFSET),
            size: read(words, object + SIZE_OFFSET),
        })
        .collect()
}

/// The check walks the records of the entry in order, and the first
/// record whose A is 0 or the command, and whose X matches the key under
/// M, decides by the right in V [OFW-4.93 lv1 a:0x31D5C8-0x31D764].
#[test]
fn the_captured_policy_entry_4_passes_the_call_of_the_game_os_partition() {
    let words = captured();
    let table = read(&words, read(&words, POLICY_TOC_SLOT));
    assert_ne!(read(&words, table), 0);
    let entry = read(
        &words,
        table + ENTRY_POINTERS_OFFSET + 8 * CREATE_REGION_POLICY_INDEX,
    );
    let records = read(&words, entry + 8) / RECORD_BYTES;
    assert_eq!(records, 2);
    let id = game_os_laid();
    let deciding = (0..records)
        .map(|i| [0, 8, 16, 24].map(|offset| read(&words, entry + 16 + i * RECORD_BYTES + offset)))
        .find(|&[x, m, a, _]| (a == 0 || a == CREATE_REGION_POLICY_COMMAND) && x & m == id & m);
    let passes = deciding.is_some_and(|[.., v]| v & CREATE_REGION_POLICY_RIGHT != 0);
    let managers = region_managers("4.93").expect("the 4.93 managers");
    assert!(passes);
    assert_eq!(managers.game_os_policy_passes, passes);
}

#[test]
fn the_captured_devices_have_the_method_tables_that_give_slot_42() {
    let words = captured();
    let managers = region_managers("4.93").expect("the 4.93 managers");
    let modelled: Vec<u64> = managers.devices.iter().map(|device| device.id).collect();
    assert_eq!(modelled, METHOD_TABLES.map(|(id, _)| id));
    for (id, table) in METHOD_TABLES {
        assert_eq!(read(&words, device(&words, id)), table, "device {id}");
    }
    for id in [5, 6] {
        assert_eq!(device(&words, id), 0, "device {id}");
        assert!(managers.device(id).is_none(), "device {id}");
    }
    assert_eq!(
        read(&words, device(&words, 3) + DEVICE_3_BYTE_OFFSET),
        0,
        "the byte that slot 42 of device 3 tests"
    );
}

#[test]
fn each_captured_region_manager_is_the_modelled_manager() {
    let words = captured();
    let managers = region_managers("4.93").expect("the 4.93 managers");
    let table = registration("4.93").expect("the 4.93 registration");
    assert_eq!(managers.devices.len(), table.devices.len());
    let mut checked = 0;
    for modelled in managers.devices {
        let object = device(&words, modelled.id);
        let RegionCreation::Manager(manager) = modelled.creation else {
            continue;
        };
        checked += 1;
        let captured_manager = read(&words, object + MANAGER_OFFSET);
        assert_eq!(
            read(&words, captured_manager + MANAGER_DEVICE_OFFSET),
            object
        );
        assert_eq!(
            listed_regions(&words, captured_manager),
            manager.regions,
            "device {}",
            modelled.id
        );
        assert_eq!(
            read(&words, captured_manager + FREE_COUNT_OFFSET),
            manager.free,
            "device {}",
            modelled.id
        );
        let registered = table.device(modelled.id).expect("a registered device");
        assert_eq!(
            read(&words, object + BLOCK_SIZE_OFFSET),
            registered.blk_size,
            "device {}",
            modelled.id
        );
    }
    assert_eq!(checked, 3, "devices 1, 3 and 4 hold a manager");
}

/// lv1 uses the storage bus object as the device for -1
/// [OFW-4.93 lv1 a:0x251BD8].
#[test]
fn the_captured_storage_bus_manager_holds_no_region_and_its_block_size_is_0() {
    let words = captured();
    let bus = read(&words, STORAGE_BUS_GLOBAL);
    let manager = read(&words, bus + MANAGER_OFFSET);
    assert_eq!(read(&words, manager + MANAGER_DEVICE_OFFSET), bus);
    assert_eq!(read(&words, manager + LIST_HEAD_OFFSET), 0);
    assert_eq!(read(&words, manager + LIST_COUNT_OFFSET), 0);
    assert_eq!(read(&words, bus + BLOCK_SIZE_OFFSET), 0);
}
