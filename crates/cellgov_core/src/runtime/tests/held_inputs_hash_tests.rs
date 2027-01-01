//! The sync-state lanes of the kept inputs.

use cellgov_mem::lanes::{contribution, LaneIndex};

use super::*;

#[path = "held_inputs_list_tests.rs"]
mod list;

const CALL: Call = Call {
    number: 24,
    inputs: [4, 0, 0, 0, 0, 0, 0, 9],
    pc: 0x100,
    lr: 0x200,
    step: 0,
};

fn at(tick: u64, unit: u64) -> (GuestTicks, UnitId) {
    (GuestTicks::new(tick), UnitId::new(unit))
}

#[test]
fn held_inputs_sync_term_lane_vector_golden_in_tick_and_unit_order() {
    assert_eq!(HeldInputs::default().sync_term(), 0);
    let lines = vec![
        RisenLine {
            interrupt: 16,
            line: Line::High,
            earlier: Some(Line::Low),
        },
        RisenLine {
            interrupt: 10,
            line: Line::Unknown,
            earlier: Some(Line::High),
        },
        RisenLine {
            interrupt: 11,
            line: Line::High,
            earlier: None,
        },
    ];
    let first = Input {
        call: Some(Call { number: 0, ..CALL }),
        lines,
        spu_interrupts: vec![(3, 0), (4, 2)],
        spu_step: Some(KeptSpuStep {
            interrupt_message: true,
            ..KeptSpuStep::default()
        }),
    };
    let second = Input {
        call: Some(CALL),
        spu_step: Some(KeptSpuStep {
            message: true,
            ..KeptSpuStep::default()
        }),
        ..Input::default()
    };
    let third = Input {
        spu_step: Some(KeptSpuStep {
            stop: Some(2),
            emptied: true,
            ..KeptSpuStep::default()
        }),
        ..Input::default()
    };
    let inputs = [(at(8, 0), third), (at(7, 3), second), (at(7, 1), first)];
    let held = HeldInputs {
        inputs: BTreeMap::from(inputs),
        ..HeldInputs::default()
    };

    let mut lanes = Vec::new();
    for (object, unit, number) in [(0, 1, 1), (1, 3, 25)] {
        let mut lane = |field, slot, value| {
            let index = LaneIndex::new(source::HELD_INPUT, object, field, slot);
            lanes.push(contribution(index, value));
        };
        lane(0, 0, 1);
        lane(1, 0, 7);
        lane(2, 0, unit);
        lane(3, 0, number);
        let values = [4, 0, 0, 0, 0, 0, 0, 9, 0x100, 0x200];
        for (slot, value) in (1..).zip(values) {
            lane(3, slot, value);
        }
        if unit == 1 {
            for (slot, value) in (0..).zip([16, 5, 10, 10, 11, 1]) {
                lane(4, slot, value);
            }
            for (slot, value) in (0..).zip([3, 1, 4, 3]) {
                lane(5, slot, value);
            }
            lane(6, 0, 1);
            lane(6, 3, 1);
        } else {
            lane(6, 0, 1);
            lane(6, 2, 1);
        }
    }
    // The input of the later tick comes last, although its unit id is the
    // lowest. Unit 0 is a lane of value 0, which adds nothing.
    for (field, slot, value) in [
        (0, 0, 1),
        (1, 0, 8),
        (6, 0, 1),
        (6, 1, 1),
        (6, 4, 1),
        (6, 5, 2),
    ] {
        let index = LaneIndex::new(source::HELD_INPUT, 2, field, slot);
        lanes.push(contribution(index, value));
    }
    let sum = lanes.into_iter().fold(0u128, u128::wrapping_add);
    assert_eq!(held.sync_term(), sum);
}
