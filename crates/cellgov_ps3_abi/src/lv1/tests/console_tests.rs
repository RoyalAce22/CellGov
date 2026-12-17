use super::*;
use crate::lv1::call::{
    lookup, LOGICAL_CONSOLE_CONSTRUCT, LOGICAL_CONSOLE_DESTRUCT, LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_SEND, LOGICAL_CONSOLE_TRY_FLUSH,
};
use crate::lv1::console_try_flush::console_try_flush_worker;
use crate::lv1::table::{table_entry, TableEntry, LIVE_TABLE_CAPTURE};

/// The memory call thunk [OFW-4.93 lv1 a:0x2C89CC], the live 4.93 table
/// entry of each memory call.
const MEMORY_CALL_THUNK: u32 = 0x2C89CC;

/// The rows of the peek capture file `file` of the probe `capture`, after
/// its header `header`, split at tabs.
fn capture_rows(capture: &str, file: &str, header: &str) -> Vec<Vec<String>> {
    let path = cellgov_micro_suite::required_peek!(capture, file);
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header), "{name}: header");
    lines
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

fn hex(cell: &str) -> u64 {
    u64::from_str_radix(cell.trim_start_matches("0x"), 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The descriptor of each console worker the module records, keyed by
/// its hypercall number: `None` when no lv1 image read shows it.
fn console_worker_descriptor(number: u64, firmware: &str) -> Option<u32> {
    match number {
        LOGICAL_CONSOLE_DESTRUCT => console_destruct_worker(firmware).map(|w| w.descriptor),
        LOGICAL_CONSOLE_TRY_FLUSH => console_try_flush_worker(firmware).map(|w| w.descriptor),
        _ => console_call_worker(firmware, number).map(|w| w.descriptor),
    }
}

/// The hypercalls whose console workers the lv1 modules record, ascending.
const CONSOLE_WORKER_CALLS: [u64; 5] = [
    LOGICAL_CONSOLE_CONSTRUCT,
    LOGICAL_CONSOLE_DESTRUCT,
    LOGICAL_CONSOLE_SEND,
    LOGICAL_CONSOLE_FLUSH,
    LOGICAL_CONSOLE_TRY_FLUSH,
];

#[test]
fn each_4_93_console_worker_descriptor_is_the_captured_memory_call_entry_of_its_number() {
    let rows = capture_rows(
        LIVE_TABLE_CAPTURE,
        "memory_call_table.tsv",
        "number\tdescriptor",
    );
    for number in CONSOLE_WORKER_CALLS {
        let descriptor = console_worker_descriptor(number, "4.93").expect("the 4.93 worker");
        assert_eq!(
            table_entry("4.93", number),
            Some(TableEntry::Handler(MEMORY_CALL_THUNK)),
            "{number}"
        );
        let row = rows
            .iter()
            .find(|row| row[0] == number.to_string())
            .unwrap_or_else(|| panic!("a row for {number}"));
        assert_eq!(hex(&row[1]), u64::from(descriptor), "{number}");
        assert_eq!(console_worker_descriptor(number, "4.92"), None, "{number}");
    }
}

#[test]
fn the_reference_console_holds_the_4_93_gate_off() {
    let worker = console_destruct_worker("4.93").expect("the 4.93 worker");
    let rows = capture_rows(
        CONSOLE_GATE_CAPTURE,
        "gate.tsv",
        "address\treads\tagree\tbyte",
    );
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(hex(&row[0]), u64::from(worker.gate));
    assert_eq!((row[1].as_str(), row[2].as_str()), ("2", "yes"));
    assert_eq!(hex(&row[3]), u64::from(CONSOLE_GATE_OFF));
    assert!(console_gate_off("4.93"));
    assert!(!console_gate_off("4.92"));
    // Each gate-off firmware needs a capture read here.
    assert_eq!(CONSOLE_GATE_OFF_FIRMWARE, ["4.93"]);
}

#[test]
fn each_firmware_with_the_gate_off_has_its_workers_read() {
    assert!(!CONSOLE_GATE_OFF_FIRMWARE.is_empty());
    for firmware in CONSOLE_GATE_OFF_FIRMWARE {
        for number in CONSOLE_WORKER_CALLS {
            assert!(
                console_worker_descriptor(number, firmware).is_some(),
                "{firmware}: {number}"
            );
        }
    }
}

/// The kernel's wrapper passes one input and reads no output; see
/// [`LOGICAL_CONSOLE_DESTRUCT`].
#[test]
fn the_destruct_row_takes_one_input_and_gives_no_output() {
    let row = lookup(LOGICAL_CONSOLE_DESTRUCT).expect("a row for 106");
    assert_eq!(
        (row.name, row.inputs, row.outputs),
        ("undocumented_function_106", 1, 0)
    );
}
