//! What each of lv1's two returns leaves in LR and CTR, and whether the
//! `hrfid` return keeps the caller's reservation.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::dispatch::{
    HRFID_CR7_FIRMWARE, HRFID_EARLY_LR_FIRMWARE, HRFID_KEEPS_CR7_FIRMWARE,
};
use cellgov_time::GuestTicks;

use super::{table, ReturnCtr, ReturnRegisters};
use crate::{HypercallAnswer, HypercallDisposition, HypercallRequest, Hypervisor};

fn request(number: u64, problem_state: bool) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(3),
        number,
        inputs: [0; 8],
        pc: 0x8000_0000_0000_2000,
        lr: 0,
        thread: Some(0),
        problem_state,
        tick: GuestTicks::new(0),
        time_base: 0,
    }
}

fn returned_at_4_93(request: &HypercallRequest) -> ReturnRegisters {
    let mut hv = Hypervisor::new();
    hv.set_firmware("4.93");
    match hv.dispatch(request) {
        HypercallDisposition::Answered(answer) => answer.return_registers(request, Some("4.93")),
        HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
    }
}

#[test]
fn the_table_return_leaves_0x1054_in_lr_and_0xa9c_where_the_last_bnel_is_at_0xa98() {
    // The last bnel is at [OFW-4.93 lv1 a:0x1050] and [OFW-1.94 lv1 a:0x0A98].
    assert_eq!(HRFID_CR7_FIRMWARE.len(), 4);
    for fw in HRFID_CR7_FIRMWARE {
        assert_eq!(table(false, Some(fw), None).lr, Some(0x1054), "{fw}");
    }
    assert_eq!(HRFID_KEEPS_CR7_FIRMWARE.len(), 2);
    for fw in HRFID_KEEPS_CR7_FIRMWARE {
        assert_eq!(table(true, Some(fw), None).lr, Some(0x0A9C), "{fw}");
    }
    assert_eq!(table(false, None, None).lr, Some(0x1054));
}

#[test]
fn the_past_the_table_return_writes_no_lr_and_no_ctr() {
    let returned = returned_at_4_93(&request(0x100, true));
    assert_eq!((returned.lr, returned.ctr), (None, ReturnCtr::Kept));
}

#[test]
fn a_4_93_table_return_gives_ctr_the_code_address_of_the_numbers_entry() {
    // The `lv1_sc_return_registers` capture shows CTR = 0x2EBD38 after a
    // refused 74 and 0x2C8B80, the Invalid HV Call function, after 14.
    let cases = [
        (74, false, 0x2E_BD38),
        (74, true, 0x2E_BD38),
        (14, false, 0x2C_8B80),
        (14, true, 0x2C_8B80),
        (0, true, 0x2C_89CC),
    ];
    for (number, problem_state, ctr) in cases {
        let returned = returned_at_4_93(&request(number, problem_state));
        assert_eq!(
            returned.ctr,
            ReturnCtr::Value(ctr),
            "{number}, problem state {problem_state}"
        );
        assert_eq!(returned.lr, Some(0x1054), "{number}");
    }
}

#[test]
fn every_image_up_to_2_17_keeps_the_reservation_with_0xa9c_in_lr_and_2_20_clears_it_with_0x1054() {
    // The return holds a store conditional from 2.20 on, in the function
    // that it calls at [OFW-2.20 lv1 a:0x1024] and [OFW-4.93 lv1 a:0x1024].
    let returned = |fw| {
        let returned = table(false, fw, None);
        (returned.lr, returned.clears_reservation)
    };
    assert_eq!(HRFID_EARLY_LR_FIRMWARE.len(), 22);
    for fw in HRFID_EARLY_LR_FIRMWARE {
        assert_eq!(returned(Some(fw)), (Some(0x0A9C), false), "{fw}");
    }
    assert_eq!(returned(Some("2.10")), (Some(0x0A9C), false));
    assert_eq!(returned(Some("2.20")), (Some(0x1054), true));
    assert_eq!(returned(Some("4.93")), (Some(0x1054), true));
    assert_eq!(returned(None), (Some(0x1054), true));
}

#[test]
fn a_privileged_answer_through_the_service_thunk_leaves_ctr_0() {
    let answer = HypercallAnswer::success([]);
    let privileged = answer.return_registers(&request(91, false), Some("4.93"));
    assert_eq!(
        (privileged.lr, privileged.ctr),
        (Some(0x1054), ReturnCtr::Value(0))
    );
    let refused = answer.return_registers(&request(91, true), Some("4.93"));
    assert_eq!(refused.ctr, ReturnCtr::Value(0x2C_89CC));
}
