//! The reads and the removals of the list of kept inputs.

use super::super::*;
use super::at;

/// The lines of one input: each device interrupt with the level that a reader
/// at an earlier tick finds.
fn lines(rises: &[(u64, Option<Line>)]) -> Input {
    let risen = |&(interrupt, earlier)| RisenLine {
        interrupt,
        line: Line::High,
        earlier,
    };
    Input {
        lines: rises.iter().map(risen).collect(),
        ..Input::default()
    }
}

#[test]
fn a_reader_finds_the_level_of_the_first_later_rise_of_each_line() {
    let held = HeldInputs {
        inputs: BTreeMap::from([
            (at(10, 1), lines(&[(1, Some(Line::Low))])),
            (at(20, 1), lines(&[(1, Some(Line::High)), (2, None)])),
            (
                at(30, 1),
                lines(&[(2, Some(Line::Unknown)), (3, Some(Line::High))]),
            ),
        ]),
        risen: (
            GuestTicks::new(40),
            lines(&[(3, Some(Line::Low)), (4, Some(Line::Low))]).lines,
        ),
        ..HeldInputs::default()
    };
    // A rise at the reader's own tick is not later than the reader.
    let rows: [(u64, &[(u64, Line)]); 3] = [
        (
            9,
            &[
                (1, Line::Low),
                (2, Line::Unknown),
                (3, Line::High),
                (4, Line::Low),
            ],
        ),
        (
            10,
            &[
                (1, Line::High),
                (2, Line::Unknown),
                (3, Line::High),
                (4, Line::Low),
            ],
        ),
        (40, &[]),
    ];
    for (tick, levels) in rows {
        let found = held.levels_before_rises(GuestTicks::new(tick));
        assert_eq!(found, levels, "tick {tick}");
    }
}

#[test]
fn a_change_of_a_line_hides_the_level_of_the_later_rises_of_that_line_only() {
    let both = [(1, Some(Line::Low)), (2, Some(Line::Low))];
    let kept = |tick| (at(tick, 1), lines(&both));
    let mut held = HeldInputs {
        inputs: BTreeMap::from([kept(10), kept(20), kept(30)]),
        ..HeldInputs::default()
    };

    held.note_changed_line(GuestTicks::new(20), 1);

    let changed = lines(&[(1, None), (2, Some(Line::Low))]);
    let expected = BTreeMap::from([kept(10), kept(20), (at(30, 1), changed)]);
    assert_eq!(held.inputs, expected);
}

#[test]
fn an_spu_that_lv1_takes_back_loses_its_kept_step_and_only_its_own_interrupts() {
    // Unit 1 runs behind physical SPU 5.
    let input = |step: bool, interrupts: &[(u64, usize)]| Input {
        spu_step: step.then(KeptSpuStep::default),
        spu_interrupts: interrupts.to_vec(),
        ..Input::default()
    };
    let mut held = HeldInputs {
        inputs: BTreeMap::from([
            (at(10, 1), input(true, &[(5, 2), (6, 2)])),
            (at(10, 2), input(true, &[(5, 0)])),
            (at(12, 3), input(false, &[(5, 1)])),
        ]),
        sending: vec![(5, 2), (6, 1)],
        ..HeldInputs::default()
    };

    assert!(held.drop_spu(5, UnitId::new(1)));

    let expected = BTreeMap::from([
        (at(10, 1), input(false, &[(6, 2)])),
        (at(10, 2), input(true, &[])),
    ]);
    assert_eq!(held.inputs, expected);
    assert_eq!(held.sending, [(6, 1)]);
    // No step of the unit is left.
    assert!(!held.drop_spu(5, UnitId::new(1)));
}
