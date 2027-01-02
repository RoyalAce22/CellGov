//! The status of the reply to the 4.93 kernel's request for the EEPROM
//! byte 0x48C0A, held to the console capture of the kernel's kept flag.

use super::*;

/// The address of the getter's object, which the kernel's TOC slot
/// r2 - 26880 holds
/// [OFW-4.93 lv2_kernel a:0x800000000005075c-0x8000000000050760]
/// [OFW-4.93 lv2_kernel a:0x80000000003492b0-0x80000000003492b4].
const KERNEL_OBJECT: u64 = 0x8000_0000_003e_2210;

/// The offset of the kept flag in the object
/// [OFW-4.93 lv2_kernel a:0x800000000004fb44].
const KEPT_FLAG: u64 = 2152;

#[test]
fn the_kernel_s_kept_flag_shows_status_0_which_the_eeprom_reply_gives() {
    // The kernel sets the flag only after the request for the EEPROM byte
    // returns status 0 [OFW-4.93 lv2_kernel a:0x800000000004fafc-0x800000000004fb44].
    // It sends that request with one authority id
    // [OFW-4.93 lv2_kernel a:0x800000000004fadc-0x800000000004fafc].
    let path = cellgov_micro_suite::required_peek!(EEPROM_REPLY_CAPTURE, "kept_flag.tsv");
    let name = path.display().to_string();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
    let lines: Vec<&str> = text.lines().collect();
    let [header, line] = lines[..] else {
        panic!("{name}: {lines:?}");
    };
    assert_eq!(header, "address\treads\tagree\tbyte", "{name}");
    let cells: Vec<&str> = line.split('\t').collect();
    let [address, "2", "yes", value] = cells[..] else {
        panic!("{name}: {line}");
    };
    assert_eq!(
        address,
        format!("{:#018x}", KERNEL_OBJECT + KEPT_FLAG),
        "{name}"
    );
    let flag = value
        .strip_prefix("0x")
        .and_then(|digits| u8::from_str_radix(digits, 16).ok())
        .unwrap_or_else(|| panic!("{name}: {value} is not a 0x hex byte"));
    assert_ne!(flag, 0, "{name}: a failed request leaves the flag clear");
    let row = game_os_eeprom_dispatcher_request("4.93", 0x6000, 0x600B).expect("a sourced reply");
    assert!(row.access.permits(0x1050_0000_0300_0001));
    assert!(row.permits_offset(0x48C0A));
    assert!(eeprom_byte(0x48C0A).is_some());
    assert_eq!(row.status, 0);
}
