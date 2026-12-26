//! The capture `lv1_network_privilege` holds the privilege mask and the
//! port flags of the network device on the reference console.

use super::*;
use crate::lv1::network::{CONSOLE_VLAN_FIELDS, NET_CONTROL_VLAN_FLAG_OFFSET};
use crate::lv1::partition::{LPAR_ID_GAME_OS, LPAR_ID_PME};

/// The four key words of the node `ios.net.eurus.lpar`. lv1 builds them
/// from the text at [OFW-4.93 lv1 a:0x329AB8-0x329AD0], whose first word
/// starts with four zero bytes.
const NODE_KEY: [&[u8; 8]; 4] = [
    b"\0\0\0\0ios\0",
    b"net\0\0\0\0\0",
    b"eurus\0\0\0",
    b"lpar\0\0\0\0",
];

fn hex(cell: &str) -> u64 {
    u64::from_str_radix(cell.trim_start_matches("0x"), 16).unwrap_or_else(|e| panic!("{cell}: {e}"))
}

/// The rows of the capture file `file` after its header `header`, split at
/// tabs.
fn rows_in(file: &str, header: &str) -> Vec<Vec<String>> {
    let path = cellgov_micro_suite::required_peek!(NET_CONTROL_PRIVILEGE_CAPTURE, file);
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some(header), "{name}: header");
    lines
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect()
}

#[test]
fn the_captured_mask_gives_the_privilege_to_the_game_os_partition_alone() {
    let rows = rows_in(
        "node.tsv",
        "fw\tlpar\tn1\tn2\tn3\tn4\taddress\treads\tagree\tv1\tv2",
    );
    assert_eq!(rows.len(), 1);
    let row = &rows[0];
    assert_eq!(row.len(), 11, "{row:?}");
    assert_eq!((row[0].as_str(), hex(&row[1])), ("4.93", LPAR_ID_PME));
    assert_eq!(
        [2, 3, 4, 5].map(|cell| hex(&row[cell])),
        NODE_KEY.map(|word| u64::from_be_bytes(*word))
    );
    assert_eq!((row[7].as_str(), row[8].as_str()), ("2", "yes"));
    assert_eq!(hex(&row[9]), NET_CONTROL_PRIVILEGE_MASK);
    let privileged: Vec<u64> = (0..64)
        .filter(|&partition| net_control_privileged(partition, NET_CONTROL_PRIVILEGE_MASK))
        .collect();
    assert_eq!(privileged, [LPAR_ID_GAME_OS]);
}

#[test]
fn the_console_port_flags_are_the_captured_bytes_at_their_offsets() {
    let rows = rows_in("flags.tsv", "address\tfield\twidth\treads\tagree\tvalue");
    assert_eq!(rows.len(), 6);
    let global = hex(&rows[0][5]);
    assert_eq!(rows[0][1], "global");
    let expected = [
        (
            "wireless",
            PORT_FLAGS_WIRELESS_OFFSET,
            CONSOLE_PORT_FLAGS.wireless,
        ),
        (
            "port_switch",
            PORT_FLAGS_SWITCH_OFFSET,
            CONSOLE_PORT_FLAGS.port_switch,
        ),
        (
            "settable_0",
            PORT_FLAGS_SETTABLE_OFFSET,
            CONSOLE_PORT_FLAGS.settable[0],
        ),
        (
            "settable_1",
            PORT_FLAGS_SETTABLE_OFFSET + 1,
            CONSOLE_PORT_FLAGS.settable[1],
        ),
        (
            "settable_2",
            PORT_FLAGS_SETTABLE_OFFSET + 2,
            CONSOLE_PORT_FLAGS.settable[2],
        ),
    ];
    for (row, (field, offset, value)) in rows[1..].iter().zip(expected) {
        assert_eq!(
            (
                row[1].as_str(),
                hex(&row[0]),
                [&row[2], &row[3], &row[4]].map(String::as_str),
                hex(&row[5])
            ),
            (field, global + offset, ["1", "2", "yes"], u64::from(value)),
            "{row:?}"
        );
    }
}

#[test]
fn port_0_and_vlan_selector_5_read_one_byte() {
    // Two captures of different days hold the byte.
    assert_eq!(PORT_FLAGS_SETTABLE_OFFSET, NET_CONTROL_VLAN_FLAG_OFFSET);
    assert_eq!(CONSOLE_PORT_FLAGS.settable[0], CONSOLE_VLAN_FIELDS.flag);
}
