//! Distinguishes a return that preserves CTR from one whose CTR value is unknown.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::table::return_ctr;
use cellgov_time::GuestTicks;

use super::{delivering_table, past_the_table, table, ExternalDelivery, ExternalRaise, ReturnCtr};
use crate::{HypercallAnswer, HypercallRequest};

/// get_logical_partition_id, a table number.
const TABLE_NUMBER: u64 = 74;

const DELIVERY: ExternalDelivery = ExternalDelivery {
    vector: 0x500,
    msr: 0x8000_0000_0000_0000,
};

fn privileged(number: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(3),
        number,
        inputs: [0; 8],
        pc: 0x8000_0000_0000_2000,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

/// The CTR of a plain answer and of an answer whose return delivers an
/// external interrupt, at `firmware`.
fn answered_ctrs(firmware: Option<&str>) -> [ReturnCtr; 2] {
    let request = privileged(TABLE_NUMBER);
    let plain = HypercallAnswer::success([]);
    let mut delivering = HypercallAnswer::success([]);
    delivering.external = Some(ExternalRaise::Deliver(DELIVERY));
    [plain, delivering].map(|answer| answer.return_registers(&request, firmware).ctr)
}

#[test]
fn a_delivering_table_return_keeps_the_table_return_s_ctr() {
    assert_eq!(
        delivering_table(false, Some("4.93"), Some(0x2E_BD38), DELIVERY).ctr,
        ReturnCtr::Value(0x2E_BD38)
    );
    for firmware in [Some("3.70"), None] {
        assert_eq!(
            delivering_table(false, firmware, None, DELIVERY).ctr,
            ReturnCtr::Unknown,
            "{firmware:?}"
        );
    }
}

#[test]
fn an_answer_with_no_capture_of_the_firmware_s_table_does_not_know_ctr() {
    for firmware in [Some("3.70"), Some("4.92"), None] {
        assert_eq!(
            answered_ctrs(firmware),
            [ReturnCtr::Unknown; 2],
            "{firmware:?}"
        );
    }
}

#[test]
fn a_4_93_answer_gives_the_live_table_s_ctr_with_or_without_a_delivery() {
    let ctr = return_ctr("4.93", TABLE_NUMBER, false).expect("4.93 gives every table CTR");
    // The `lv1_sc_return_registers` capture shows CTR = 0x2EBD38 after 74.
    assert_eq!(ctr, 0x2E_BD38);
    assert_eq!(answered_ctrs(Some("4.93")), [ReturnCtr::Value(ctr); 2]);
}

#[test]
fn the_past_the_table_return_keeps_ctr() {
    assert_eq!(past_the_table(0x100, 0x37_2D08).ctr, ReturnCtr::Kept);
}

#[test]
fn a_table_return_with_no_table_ctr_does_not_know_ctr() {
    for firmware in [Some("3.70"), Some("4.92"), None] {
        assert_eq!(
            table(false, firmware, None).ctr,
            ReturnCtr::Unknown,
            "{firmware:?}"
        );
    }
}

#[test]
fn a_table_return_with_a_table_ctr_gives_that_value() {
    assert_eq!(
        table(true, Some("4.93"), Some(0x2E_BD38)).ctr,
        ReturnCtr::Value(0x2E_BD38)
    );
}
