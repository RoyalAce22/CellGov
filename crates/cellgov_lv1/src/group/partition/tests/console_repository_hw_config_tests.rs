//! The hypervisor answers the 4.93 kernel's `sys.hw.config` read with the
//! node that lv1 holds on the reference console, read from the committed
//! capture `tests/micro/lv1/lv1_repository_hw_config`.

use cellgov_event::UnitId;
use cellgov_ps3_abi::lv1::repository::{field, first_field, HW_CONFIG_CAPTURE};
use cellgov_time::GuestTicks;

use super::capture_support::{captured_node, hex};
use crate::{HypercallDisposition, HypercallRequest, Hypervisor};

/// The kernel's read function puts lpar 1 in r3 and the four key words
/// in r4 to r7 before its `sc`
/// [OFW-4.93 lv2_kernel a:0x80000000000922c4-0x80000000000922fc]. The key
/// wrapper calls it from
/// [OFW-4.93 lv2_kernel a:0x8000000000095b28]. lv1 returns status 0 with
/// v1 and v2 when it finds the node [OFW-4.93 lv1 a:0x2E53AC-0x2E53B8].
#[test]
fn the_hw_config_read_answers_status_0_and_the_captured_node_values() {
    let Some(row) = captured_node(HW_CONFIG_CAPTURE) else {
        return;
    };
    let inputs = [
        1,
        first_field(b"sys", 0),
        field(b"hw", 0),
        field(b"config", 0),
        0,
        0,
        0,
        0,
    ];
    assert_eq!(row[1].parse::<u64>().expect("a decimal lpar"), inputs[0]);
    assert_eq!(
        [hex(&row[2]), hex(&row[3]), hex(&row[4]), hex(&row[5])],
        [inputs[1], inputs[2], inputs[3], inputs[4]],
        "the captured key"
    );
    let request = HypercallRequest {
        unit: UnitId::new(0),
        number: 91,
        inputs,
        pc: 0x8000_0000_0009_22fc,
        lr: 0x8000_0000_0009_5b2c,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::ZERO,
    };
    let mut hv = Hypervisor::new();
    hv.set_firmware(&row[0]);
    let answer = match hv.dispatch(&request) {
        HypercallDisposition::Answered(answer) => answer,
        HypercallDisposition::Refused(refusal) => panic!("{refusal}"),
    };
    assert_eq!(answer.r3, 0, "r3");
    let outputs = answer.outputs().expect("r4 to r10");
    assert_eq!(outputs[..2], [hex(&row[9]), hex(&row[10])], "r4 and r5");
}
