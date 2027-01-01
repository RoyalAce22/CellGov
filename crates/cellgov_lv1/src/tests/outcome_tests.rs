//! What CellGov did with a hypercall, for the log.

use cellgov_diag::{Gap, Outcome, System};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::{
    GET_LOGICAL_PARTITION_ID, LOGICAL_CONSOLE_FLUSH, READ_REPOSITORY_NODE,
    SHUTDOWN_LOGICAL_PARTITION,
};
use cellgov_time::GuestTicks;

use super::{unmodelled, SECOND_VALUE};
use crate::{
    answer, CallerTranslation, GroupStates, HypercallAnswer, HypercallDisposition,
    HypercallRequest, UnsourcedWrite,
};

const FIRMWARE: Option<&str> = Some("4.93");

fn request(number: u64) -> HypercallRequest {
    HypercallRequest {
        unit: UnitId::new(0),
        number,
        inputs: [0; 8],
        pc: 0x8000_0000_0000_fc54,
        lr: 0,
        thread: Some(0),
        problem_state: false,
        tick: GuestTicks::new(10),
        time_base: 0,
    }
}

/// The outcome of `request` at the firmware version `firmware`.
fn outcome_at(request: &HypercallRequest, firmware: Option<&str>) -> Outcome {
    let groups = GroupStates::default();
    let memory = GuestMemory::new(0);
    let caller = CallerTranslation::Loads;
    answer(request, caller, firmware, &groups, &memory).outcome(request, firmware)
}

/// A number past the end of lv1's table.
const PAST_THE_TABLE: u64 = 256;

#[test]
fn a_call_is_handled_stubbed_or_missing() {
    let registers = unmodelled("the registers that lv1 leaves unset")
        .needs("a capture of lv1's hypercall table at this firmware");
    let service = unmodelled("the registers that a service of lv1 leaves unset");
    let nameless = Gap::not_modelled(System::Lv1, "a hypercall with no name");
    let cases = [
        (GET_LOGICAL_PARTITION_ID, FIRMWARE, Outcome::Handled),
        (PAST_THE_TABLE, FIRMWARE, Outcome::Handled),
        (SHUTDOWN_LOGICAL_PARTITION, FIRMWARE, Outcome::Handled),
        (LOGICAL_CONSOLE_FLUSH, FIRMWARE, Outcome::Stubbed(service)),
        (GET_LOGICAL_PARTITION_ID, None, Outcome::Stubbed(registers)),
        // CellGov knows the size of the table only at a known firmware.
        (PAST_THE_TABLE, None, Outcome::Missing(nameless)),
    ];
    for (number, firmware, outcome) in cases {
        assert_eq!(
            outcome_at(&request(number), firmware),
            outcome,
            "{number} at {firmware:?}"
        );
    }
}

#[test]
fn an_answer_with_a_value_that_no_source_gives_is_a_stub_for_it() {
    // The number is no service of lv1, so each register has a source.
    let direct = request(GET_LOGICAL_PARTITION_ID);
    let outcome = |answer| HypercallDisposition::Answered(answer).outcome(&direct, FIRMWARE);
    let sourced = HypercallAnswer::success([2]);
    assert_eq!(outcome(sourced.clone()), Outcome::Handled);

    let assumed = sourced.clone().assuming(SECOND_VALUE);
    assert_eq!(outcome(assumed.clone()), Outcome::Stubbed(SECOND_VALUE));
    // The service of a repository read also leaves registers unset. The value
    // that the handler names comes first.
    let read = request(READ_REPOSITORY_NODE);
    assert_eq!(
        HypercallDisposition::Answered(assumed).outcome(&read, FIRMWARE),
        Outcome::Stubbed(SECOND_VALUE)
    );

    let mut written = sourced;
    written.unsourced.push(UnsourcedWrite {
        range: ByteRange::new(GuestAddr::new(0x1000), 8).expect("8 bytes"),
        what: "a word of the test",
    });
    let word = unmodelled("a word of the test");
    assert_eq!(outcome(written), Outcome::Stubbed(word));
}
