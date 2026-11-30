use super::{entry_address, return_ctr};

#[test]
fn a_handler_entry_gives_its_code_address() {
    assert_eq!(entry_address("4.93", 74), Some(0x2E_BD38));
    assert_eq!(entry_address("4.93", 0), Some(0x2C_89CC));
    assert_eq!(entry_address("4.93", 255), Some(0x2E_BE34));
}

#[test]
fn an_invalid_entry_gives_the_invalid_hv_call_function() {
    // The 4.93 Invalid HV Call function is at [OFW-4.93 lv1 a:0x2C8B80].
    assert_eq!(entry_address("4.93", 14), Some(0x2C_8B80));
}

#[test]
fn a_number_past_the_table_or_a_firmware_with_no_captured_table_gives_none() {
    assert_eq!(entry_address("4.93", 256), None);
    assert_eq!(entry_address("3.70", 74), None);
    assert_eq!(entry_address("1.94", 14), None);
}

#[test]
fn a_privileged_call_through_the_service_thunk_returns_with_ctr_0() {
    // 0 and 91 hold the thunk; the thunk's reply loop counts CTR to 0.
    assert_eq!(return_ctr("4.93", 0, false), Some(0));
    assert_eq!(return_ctr("4.93", 91, false), Some(0));
    // A problem-state call to the thunk is refused before the thunk runs.
    assert_eq!(return_ctr("4.93", 91, true), Some(0x2C_89CC));
    // Other entries keep the code address that the vector put in CTR.
    assert_eq!(return_ctr("4.93", 74, false), Some(0x2E_BD38));
    assert_eq!(return_ctr("4.93", 14, false), Some(0x2C_8B80));
    assert_eq!(return_ctr("3.70", 91, false), None);
}
