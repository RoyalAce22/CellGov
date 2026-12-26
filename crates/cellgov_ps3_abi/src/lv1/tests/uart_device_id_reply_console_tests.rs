//! The status of the reply to the kernel's own request 0x19003, held
//! to the console capture of the device ID bytes that the kernel keeps.

use super::*;

/// The address of the 16 device ID bytes, which the kernel's TOC slot
/// r2 - 26824 holds
/// [OFW-4.93 lv2_kernel a:0x80000000003492e8-0x80000000003492ec].
const KERNEL_DEVICE_ID: u64 = 0x8000_0000_003e_2e30;

#[test]
fn the_kernel_s_kept_device_id_shows_status_0_which_the_reply_to_its_own_request_gives() {
    // The kernel's start code writes 0 in each device ID byte when its
    // request returns a status other than 0
    // [OFW-4.93 lv2_kernel a:0x8000000000051f34-0x8000000000051f3c]
    // [OFW-4.93 lv2_kernel a:0x8000000000052000-0x8000000000052044].
    // It sends that request with one authority id
    // [OFW-4.93 lv2_kernel a:0x8000000000051f1c-0x8000000000051f34].
    let path = cellgov_micro_suite::required_peek!(DEVICE_ID_REPLY_CAPTURE, "device_id_word.tsv");
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let lines: Vec<&str> = text.lines().collect();
    let [header, line] = lines[..] else {
        panic!("{name}: {lines:?}");
    };
    assert_eq!(header, "address\treads\tagree\tword", "{name}");
    let cells: Vec<&str> = line.split('\t').collect();
    let [address, "2", "yes", value] = cells[..] else {
        panic!("{name}: {line}");
    };
    assert_eq!(address, format!("{KERNEL_DEVICE_ID:#018x}"), "{name}");
    let word = value
        .strip_prefix("0x")
        .and_then(|digits| u32::from_str_radix(digits, 16).ok())
        .unwrap_or_else(|| panic!("{name}: {value} is not a 0x hex word"));
    assert_ne!(word, 0, "{name}: a failed request leaves 0 in the word");
    let row = game_os_identity_dispatcher_request("4.93", 0x19000, 0x19003).expect("a row");
    assert!(row.access.permits(0x1050_0000_0300_0001));
    assert_eq!(row.status, 0);
}
