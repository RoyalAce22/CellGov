//! The answers of the service calls, against the reply words that lv1's
//! services write.

use cellgov_event::UnitId;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::repository::{field, first_field};
use cellgov_ps3_abi::lv1::service_reply::{output_source, OutputSource};
use cellgov_ps3_abi::lv1::table::runs_service;
use cellgov_time::GuestTicks;

use crate::{
    answer, answered_numbers, CallerTranslation, GroupStates, HypercallAnswer,
    HypercallDisposition, HypercallRequest,
};

fn request(number: u64, inputs: [u64; 8]) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(3),
        number,
        inputs,
        pc: 0x8000_0000_0000_fc54,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(10),
        time_base: 0,
    }
}

fn answered(request: &HypercallRequest) -> HypercallAnswer {
    let disposition = answer(
        request,
        CallerTranslation::Loads,
        Some("4.93"),
        &GroupStates::default(),
        &GuestMemory::new(0),
    );
    match disposition {
        HypercallDisposition::Answered(answer) => answer,
        HypercallDisposition::Refused(refusal) => panic!("{refusal:?}"),
    }
}

#[test]
fn each_answered_service_has_a_reply_row() {
    let services: Vec<u64> = answered_numbers()
        .into_iter()
        .filter(|&number| runs_service("4.93", number, false) == Some(true))
        .collect();
    assert!(!services.is_empty());
    for number in services {
        assert_ne!(
            output_source("4.93", number, false, 0),
            OutputSource::Unknown,
            "{number}"
        );
    }
}

#[test]
fn a_service_answer_gives_a_value_only_to_a_sourced_output() {
    let (ss, bus_1) = (first_field(b"ss", 0), first_field(b"bus", 1));
    let (fself, control) = (field(b"fself", 0), field(b"control", 0));
    let cases = [
        (0, [0x10_0000, 20, 0, 0, 0, 0, 0, 0], 2),
        (0, [1, 12, 0, 0, 0, 0, 0, 0], 0),
        // No partition segment holds the bus address, so the call fails.
        (15, [0, 0, 0, 1, 0, 0, 0, 0], 0),
        // `ss.param.fself.control`, then the absent `bus.1.dev.1.intr.2`.
        (91, [1, ss, field(b"param", 0), fself, control, 0, 0, 0], 2),
        (
            91,
            [1, bus_1, field(b"dev", 1), field(b"intr", 2), 0, 0, 0, 0],
            2,
        ),
        (105, [1, 0, 0, 0, 0, 0, 0, 0], 0),
        (106, [1, 0, 0, 0, 0, 0, 0, 0], 0),
        (107, [1, 5, 0x4142_4344_4500_0000, 0, 0, 0, 0, 0], 1),
        (109, [1, 0, 0, 0, 0, 0, 0, 0], 0),
        (116, [0, 0x1000_0000, 12, 0, 0, 0, 0, 0], 1),
        (116, [u64::MAX, 0x1000_0000, 12, 0, 0, 0, 0, 0], 0),
        // The partition holds no segment, so the release fails.
        (117, [0; 8], 0),
        // The vas id 0 names no selected address space, so the call fails.
        (122, [0; 8], 0),
        (231, [1, 0, 0, 0, 0, 0, 0, 0], 0),
    ];
    for (number, inputs, sourced) in cases {
        let request = request(number, inputs);
        let answer = answered(&request);
        assert_eq!(
            answer.output_source(&request, Some("4.93")),
            OutputSource::Service(sourced),
            "{number} {inputs:x?}"
        );
        let outputs = answer.outputs().unwrap();
        assert_eq!(
            outputs[usize::from(sourced)..],
            [0; 7][usize::from(sourced)..],
            "{number} {inputs:x?}"
        );
    }
}

#[test]
fn the_sources_of_an_answer_follow_its_return_path_caller_state_and_firmware() {
    let past = request(256, [0; 8]);
    let registers = crate::return_path::past_the_table(256, 0x37_2D08);
    let answer = HypercallAnswer::past_the_table(5, registers);
    for firmware in [Some("4.93"), Some("3.70")] {
        assert_eq!(
            answer.output_source(&past, firmware),
            OutputSource::Every,
            "{firmware:?}"
        );
    }
    // The vector answers a problem-state 91 before the service thunk runs.
    let mut denied = request(91, [1, 0, 0, 0, 0, 0, 0, 0]);
    denied.problem_state = true;
    assert_eq!(
        answered(&denied).output_source(&denied, Some("4.93")),
        OutputSource::Every
    );
    // A table answer needs the firmware's table.
    let table = HypercallAnswer::success([]);
    let allocation = request(0, [0; 8]);
    for firmware in [None, Some("3.70")] {
        assert_eq!(
            table.output_source(&allocation, firmware),
            OutputSource::Unknown,
            "{firmware:?}"
        );
    }
}
