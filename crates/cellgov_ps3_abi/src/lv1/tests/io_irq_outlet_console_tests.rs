//! The 4.93 outlet ids of the kernel's `construct_io_irq_outlet` calls,
//! held to the console capture of the outlets that lv1 binds.

use super::*;
use crate::lv1::event_port::STORAGE_DEVICE_PORT_CAPTURE;

/// The global that holds the io irq table T, from the TOC slot at
/// r2 - 10528 [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8]
/// [OFW-4.93 lv1 a:0x357718-0x35771C].
const TABLE_GLOBAL: u64 = 0x37_40E0;

/// The offset in T of the outlet of interrupt id 0. Interrupt id `id` is
/// 24 x `id` higher [OFW-4.93 lv1 a:0x2C03F8-0x2C0424]
/// [OFW-4.93 lv1 a:0x2BEDD4].
const ENTRY_OFFSET: u64 = 40;

/// The offset in T of the claim word of interrupt id 0. Interrupt id `id`
/// is 8 x `id` higher [OFW-4.93 lv1 a:0x2C0428-0x2C0438].
const CLAIM_OFFSET: u64 = 1560;

/// The offset in an object of its id in the partition's object table
/// [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC].
const ID_OFFSET: u64 = 72;

/// The offset in an outlet of its partition [OFW-4.93 lv1 a:0x2DF71C].
const PARTITION_OFFSET: u64 = 120;

/// The offset in a partition of its partition word, which is 2 for the
/// game OS partition; see the capture of the storage device ports.
const PARTITION_ID_OFFSET: u64 = 80;

/// The slot of id 0 in segment 0 of the game OS partition's object table.
/// The slot of id `id` is 8 x `id` higher; see the capture of the storage
/// device ports.
const OBJECT_SLOTS: u64 = 0x12_DB80;

/// The value of the doubleword at `address` in the file `name` of the
/// capture `capture`, or `None` when the file holds no row for it. Both
/// reads of the doubleword must agree.
fn captured_in(capture: &str, name: &str, address: u64) -> Option<u64> {
    let path =
        cellgov_micro_suite::reference_peek!(capture, name).expect("the probe has a capture");
    let file = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
    let mut lines = text.lines();
    assert_eq!(
        lines.next(),
        Some("address\treads\tagree\tdoubleword"),
        "{file}: header"
    );
    let hex = |cell: &str| {
        let digits = cell
            .strip_prefix("0x")
            .unwrap_or_else(|| panic!("{file}: {cell} is not 0x hex"));
        u64::from_str_radix(digits, 16).unwrap_or_else(|e| panic!("{file}: {cell}: {e}"))
    };
    let row: Vec<&str> = lines
        .map(|line| line.split('\t').collect::<Vec<_>>())
        .find(|row| row.first().map(|cell| hex(cell)) == Some(address))?;
    assert_eq!(row.len(), 4, "{file}: {address:#x} columns");
    assert_eq!(row[1..3], ["2", "yes"], "{file}: {address:#x}");
    Some(hex(row[3]))
}

/// The doubleword at `address` in the capture's file `name`. Panics
/// unless the file holds a row for it.
fn captured(name: &str, address: u64) -> u64 {
    captured_in(IO_IRQ_OUTLET_CAPTURE, name, address)
        .unwrap_or_else(|| panic!("{name}: no row for {address:#x}"))
}

/// Each interrupt id whose table entry holds an outlet, with the outlet.
fn bound_outlets() -> Vec<(u64, u64)> {
    let table = captured("table.tsv", TABLE_GLOBAL);
    (0..=IO_IRQ_INTERRUPT_ID_MAX)
        .map(|id| (id, captured("entries.tsv", table + ENTRY_OFFSET + 24 * id)))
        .filter(|&(_, outlet)| outlet != 0)
        .collect()
}

/// Whether the probes this file reads have captures under the reference
/// profile.
fn has_capture() -> bool {
    cellgov_micro_suite::reference_peek_dir!(IO_IRQ_OUTLET_CAPTURE).is_some()
        && cellgov_micro_suite::reference_peek_dir!(STORAGE_DEVICE_PORT_CAPTURE).is_some()
}

#[test]
fn the_4_93_rows_are_the_interrupt_ids_and_outlet_ids_that_the_console_table_binds() {
    if !has_capture() {
        return;
    }
    let console: Vec<(u64, u64, u64)> = bound_outlets()
        .into_iter()
        .map(|(interrupt, outlet)| {
            (
                PORT_SETUP_SC,
                interrupt,
                captured("outlets.tsv", outlet + ID_OFFSET),
            )
        })
        .collect();
    let rows: Vec<(u64, u64, u64)> = GAME_OS_IO_IRQ_OUTLETS
        .iter()
        .find(|calls| calls.firmware == "4.93")
        .expect("the 4.93 rows")
        .outlets
        .iter()
        .map(|call| (call.sc, call.interrupt, call.id))
        .collect();
    assert_eq!(console.len(), 4);
    assert_eq!(rows, console);
}

#[test]
fn each_bound_outlet_is_the_game_os_partitions_object_with_its_id_and_has_no_claim() {
    if !has_capture() {
        return;
    }
    let table = captured("table.tsv", TABLE_GLOBAL);
    let outlets = bound_outlets();
    assert_eq!(outlets.len(), 4);
    for (interrupt, outlet) in outlets {
        let partition = captured("outlets.tsv", outlet + PARTITION_OFFSET);
        assert_eq!(
            captured_in(
                STORAGE_DEVICE_PORT_CAPTURE,
                "partition.tsv",
                partition + PARTITION_ID_OFFSET
            ),
            Some(2),
            "interrupt {interrupt}: the partition word"
        );
        let id = captured("outlets.tsv", outlet + ID_OFFSET);
        assert_eq!(
            captured("object_table.tsv", OBJECT_SLOTS + 8 * id),
            outlet,
            "interrupt {interrupt}: slot {id}"
        );
        assert_eq!(
            captured("claims.tsv", table + CLAIM_OFFSET + 8 * interrupt),
            0,
            "interrupt {interrupt}: claim"
        );
    }
}

#[test]
fn the_lookup_gives_each_row_only_at_its_firmware_sc_and_interrupt_id() {
    assert_eq!(
        game_os_io_irq_outlet_id("4.93", PORT_SETUP_SC, 10),
        Some(28)
    );
    assert_eq!(
        game_os_io_irq_outlet_id("4.93", PORT_SETUP_SC, 47),
        Some(31)
    );
    assert_eq!(game_os_io_irq_outlet_id("4.93", PORT_SETUP_SC, 12), None);
    assert_eq!(
        game_os_io_irq_outlet_id("4.93", PORT_SETUP_SC + 4, 10),
        None
    );
    assert_eq!(game_os_io_irq_outlet_id("4.92", PORT_SETUP_SC, 10), None);
}
