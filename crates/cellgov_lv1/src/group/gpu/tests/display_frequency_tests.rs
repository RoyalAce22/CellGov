use super::super::attribute::attribute;
use super::super::display_event::{self, tests as events};
use super::super::gpu_attribute;
use super::super::storage::tests::{Machine, FIRST_CONTEXT};
use super::super::{GpuContext, GpuOpen, GpuRegions};
use super::*;
use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::StateChange;
use cellgov_event::UnitId;
use cellgov_mem::lanes::{contribution, LaneIndex};
use cellgov_ps3_abi::lv1::call::{GPU_ATTRIBUTE, GPU_CONTEXT_ATTRIBUTE};

/// 1331330 time base ticks of 40 guest ticks each.
const P: u64 = 53_253_200;

/// A vertical blank of the video mode.
const BLANK: u64 = 1_000_000;

fn context(slot: u32) -> GpuChange {
    let context = GpuContext {
        memory_slot: 0,
        system_mode: 0x200,
    };
    GpuChange::ContextAllocated { slot, context }
}

/// An open with a context, whose video mode has a vertical blank at
/// [`BLANK`].
fn opened() -> GpuState {
    let mut state = GpuState::default();
    let regions = GpuRegions {
        local_memory: 0,
        lv1_area: 0,
        kept_area: 0,
        register_area: 0,
    };
    let open = GpuOpen { r3: 0 };
    state.apply(GpuChange::Opened { open, regions });
    state.apply(context(0));
    state.apply(GpuChange::DisplayEventDue(Some(GuestTicks::new(BLANK))));
    state
}

/// The answer of the call at `tick`.
fn answer(state: &GpuState, number: u64, tick: u64, inputs: &[u64]) -> HypercallDisposition {
    let mut registers = [0; 8];
    registers[..inputs.len()].copy_from_slice(inputs);
    let request = HypercallRequest {
        unit: UnitId::new(1),
        number,
        inputs: registers,
        pc: 0,
        lr: 0,
        thread: Some(1),
        problem_state: false,
        tick: GuestTicks::new(tick),
        time_base: 0,
    };
    match number {
        GPU_ATTRIBUTE => gpu_attribute::attribute(&request, Some("4.93"), state),
        _ => attribute(&request, Some("4.93"), state),
    }
}

/// Runs the call at `tick`, applies its changes and gives r3.
fn run(state: &mut GpuState, number: u64, tick: u64, inputs: &[u64]) -> u64 {
    let disposition = answer(state, number, tick, inputs);
    let HypercallDisposition::Answered(answer) = disposition else {
        panic!("not answered: {inputs:x?} {disposition:?}");
    };
    for change in answer.changes {
        let StateChange::Gpu(change) = change else {
            panic!("not a GPU change: {change:?}");
        };
        state.apply(*change);
    }
    answer.r3
}

fn next(state: &GpuState) -> Option<u64> {
    state.next_display_event().map(GuestTicks::raw)
}

/// - [OFW-4.93 lv1 a:0x2238C4-0x223968] selects the unit and the frequency.
/// - [OFW-4.93 lv1 a:0x223A48-0x223B50] starts the clock.
/// - [OFW-4.93 lv1 a:0x223A1C-0x223A40] turns the unit off.
/// - [OFW-4.93 lv1 a:0x2239BC-0x223A00] keeps the frequency number.
/// - [OFW-4.93 lv1 a:0x223574-0x2235A0] turns the unit of a flip mode on.
/// - [OFW-4.93 lv1 a:0x211494-0x2114A4] tests all 64 bits of r5.
#[test]
fn a_frequency_a_flip_mode_or_an_uncoupling_moves_the_next_display_event() {
    const OPEN: [[u32; 2]; 2] = [[2, 2], [2, 2]];
    const CLOCK: [[u32; 2]; 2] = [[2, 2], [3, 2]];
    const OFF: [[u32; 2]; 2] = [[2, 2], [4, 2]];
    const HIGH: u64 = 9 << 32;
    let clock = (2_000, [0x108, 1, 3, 1]);
    let off = (3_000, [0x108, 1, 4, 1]);
    // Each row: the calls, each a tick with r4 to r7, then the frequency
    // numbers and the next display event.
    type Row<'a> = (&'a str, &'a [(u64, [u64; 4])], [[u32; 2]; 2], Option<u64>);
    #[rustfmt::skip]
    let rows: [Row<'_>; 23] = [
        ("the clock", &[clock], CLOCK, Some(2_000 + P)),
        ("the clock, high words", &[(5, [0x108, HIGH | 1, HIGH | 3, HIGH | 1])], CLOCK, Some(5 + P)),
        ("the clock again", &[clock, (7_000, [0x108, 1, 3, 1])], CLOCK, Some(7_000 + P)),
        ("the video mode, while it runs", &[(BLANK + 5, [0x108, 1, 2, 1])], OPEN, Some(BLANK)),
        ("frequency 1, before a blank", &[clock, (BLANK - 1, [0x108, 1, 1, 1])], [[2, 2], [1, 2]], Some(BLANK)),
        ("frequency 2, at a blank", &[clock, (BLANK, [0x108, 1, 2, 1])], OPEN, Some(BLANK + P)),
        ("frequency 2, before the third blank", &[off, (BLANK + 2 * P - 1, [0x108, 1, 2, 1])], OPEN, Some(BLANK + 2 * P)),
        ("off", &[off], OFF, None),
        ("the clock, then off", &[clock, off], OFF, None),
        ("the clock, then off, then a flip mode of head 0", &[clock, off, (BLANK, [0x101, 0, 2, 0])], OFF, None),
        ("off, then the clock", &[off, clock], CLOCK, Some(2_000 + P)),
        ("off, then frequency 2", &[off, (BLANK + 1, [0x108, 1, 2, 1])], OPEN, Some(BLANK + P)),
        ("off, then a flip mode of head 0", &[off, (BLANK, [0x101, 0, 2, 0])], OFF, None),
        ("off, then a flip mode of head 1", &[off, (BLANK, [0x101, 1, 2, 0])], OFF, Some(BLANK + P)),
        ("off, then a coupling", &[off, (BLANK, [0x109, 1, 0, 0])], OFF, None),
        ("off, then a coupling by a high word", &[off, (BLANK, [0x109, 1 << 32, 0, 0])], OFF, None),
        ("off, then an uncoupling", &[off, (BLANK, [0x109, 0, 0, 0])], OFF, Some(BLANK + P)),
        ("the clock, then a flip mode", &[clock, (BLANK, [0x101, 1, 2, 0])], CLOCK, Some(2_000 + P)),
        ("off for head 0", &[(9, [0x108, 0, 4, 1])], [[4, 2], [2, 2]], Some(BLANK)),
        ("the video mode for head 0", &[(9, [0x108, 0, 1, 1])], [[1, 2], [2, 2]], Some(BLANK)),
        ("the second event off", &[(9, [0x108, 1, 4, 2])], [[2, 2], [2, 4]], Some(BLANK)),
        ("the second event off for head 0", &[(9, [0x108, 0, 4, 2])], [[2, 4], [2, 2]], Some(BLANK)),
        ("the second event for head 0", &[(9, [0x108, 0, 1, 2])], [[2, 1], [2, 2]], Some(BLANK)),
    ];
    for (name, calls, numbers, event) in rows {
        let mut state = opened();
        for &(tick, [r4, r5, r6, r7]) in calls {
            let inputs = [0, r4, r5, r6, r7];
            assert_eq!(run(&mut state, GPU_CONTEXT_ATTRIBUTE, tick, &inputs), 0);
        }
        assert_eq!(state.display_frequency().numbers, numbers, "{name}");
        assert_eq!(next(&state), event, "{name}");
        // A clock that is off has no time of a next event.
        let frequency = state.display_frequency();
        let timed = matches!(frequency.source, GpuEventSource::Clock(Some(_)));
        assert!(frequency.on || !timed, "{name}");
        // The queries 1 and 2 of gpu_attribute give the numbers.
        let queried = [0, 1].map(|head| {
            [1, 2].map(|query| run(&mut state, GPU_ATTRIBUTE, 0, &[0x202, head, query]) as u32)
        });
        assert_eq!(queried, numbers, "{name}");
        let coupling = calls.last().filter(|(_, call)| call[0] == 0x109);
        let coupled = coupling.is_some_and(|(_, call)| call[1] != 0);
        assert_eq!(state.display().map(|gpu| gpu.coupled), Some(coupled));
    }
    // Head 0 shows the driven output, so its calls move the event.
    let mut state = opened();
    for (number, inputs) in [
        (GPU_ATTRIBUTE, [1, 0, 1, 0, 0]),
        (GPU_ATTRIBUTE, [1, 1, 0, 0, 0]),
        (GPU_CONTEXT_ATTRIBUTE, [0, 0x108, 0, 3, 1]),
    ] {
        assert_eq!(run(&mut state, number, 40, &inputs), 0);
    }
    assert_eq!(next(&state), Some(40 + P));
    // The uncoupling of gpu_attribute turns the events on too.
    let mut state = opened();
    run(&mut state, GPU_CONTEXT_ATTRIBUTE, 1, &[0, 0x108, 1, 4, 1]);
    assert_eq!(run(&mut state, GPU_ATTRIBUTE, BLANK, &[3, 0]), 0);
    assert_eq!(next(&state), Some(BLANK + P));
}

#[test]
fn a_frequency_change_that_the_model_cannot_do_is_refused_by_name() {
    // Each row: the calls before at tick 9, the tick of the refused call, the
    // call and what is missing.
    let clock = (GPU_CONTEXT_ATTRIBUTE, [0, 0x108, 1, 3, 1]);
    let off = (GPU_CONTEXT_ATTRIBUTE, [0, 0x108, 1, 4, 1]);
    let refused = [
        (vec![], 9, [0, 0x108, 1, 1, 2], SECOND_EVENT),
        (vec![], 9, [0, 0x108, 1, 3, 2], SECOND_EVENT),
        (vec![], 9, [0, 0x108, 0, 3, 2], SECOND_EVENT),
        (vec![], 9, [0, 0x108, 0, 3, 1], NO_FIELD),
        (vec![], BLANK, [0, 0x108, 1, 3, 1], EVENT_DUE),
        (vec![], BLANK, [0, 0x108, 1, 4, 1], EVENT_DUE),
        (vec![clock], 9 + P, [0, 0x108, 1, 2, 1], EVENT_DUE),
        (vec![clock, off], 9, [0, 0x101, 1, 2, 0], STOPPED_CLOCK),
        (vec![clock, off], 9, [0, 0x109, 0, 0, 0], STOPPED_CLOCK),
    ]
    .map(|(before, tick, call, missing)| (before, tick, GPU_CONTEXT_ATTRIBUTE, call, missing));
    let uncoupling = (
        vec![clock, off],
        9,
        GPU_ATTRIBUTE,
        [3, 0, 0, 0, 0],
        STOPPED_CLOCK,
    );
    for (before, tick, number, call, missing) in refused.into_iter().chain([uncoupling]) {
        let mut state = opened();
        for (number, inputs) in before {
            assert_eq!(run(&mut state, number, 9, &inputs), 0);
        }
        let refusal = HypercallRefusal::UnmodelledInput {
            number,
            unit: UnitId::new(1),
            pc: 0,
            what: missing.what,
        };
        let answer = answer(&state, number, tick, &call);
        assert_eq!(answer, HypercallDisposition::Refused(refusal), "{call:x?}");
    }
}

#[test]
fn the_clock_gives_display_events_that_complete_a_flip_of_the_head() {
    const CALL_TICK: u64 = 49_263;
    let mut machine: Machine = events::machine(&[0x200]);
    let due = |machine: &Machine| next(machine.hv.groups().gpu());
    let calls = [
        // The flip waits for the display event, in flip mode 2.
        ([0x102, 1, 0, 0], Some(CALL_TICK + P)),
        ([0x108, 1, 4, 1], None),
        ([0x108, 1, 3, 1], Some(CALL_TICK + P)),
    ];
    for ([r4, r5, r6, r7], event) in calls {
        let inputs = [FIRST_CONTEXT, r4, r5, r6, r7];
        assert_eq!(machine.call(GPU_CONTEXT_ATTRIBUTE, &inputs), 0);
        assert_eq!(due(&machine), event, "{r4:#x} {r6}");
    }
    for event in [1, 2] {
        events::raise(&mut machine, 0).expect("the event");
        assert_eq!(due(&machine), Some(CALL_TICK + (event + 1) * P));
        // The clock started at the tick of the context, so a video blank comes
        // at this time too. Only the source tells them apart.
        let source = machine.hv.groups().gpu().display_frequency().source;
        let clock = GpuEventSource::Clock(Some(GuestTicks::new(CALL_TICK + (event + 1) * P)));
        assert_eq!(source, clock, "after event {event}");
        // The count of events of head 1, and its flip status word.
        let count = machine.words(events::block(0) + 0x1128, 2);
        assert_eq!(count, [0, event as u32]);
        assert_eq!(
            machine.words(events::block(0) + 0x1100, 1),
            [0x8000_0000],
            "after event {event}"
        );
    }
}

/// - [OFW-4.93 lv1 a:0x225114-0x225144] marks a flip as late for a nonzero counter.
/// - [OFW-4.93 lv1 a:0x225148-0x225198] can remove the mark again.
/// - [OFW-4.93 lv1 a:0x224CC8-0x224CF8] clears the counter.
/// - [OFW-4.93 lv1 a:0x224BE8-0x224C1C] clears nothing with no head.
#[test]
fn a_mode_2_flip_after_a_blank_with_no_display_event_is_refused_by_name() {
    /// What comes before the flip.
    enum Step {
        /// A call, with r4 to r7.
        Call([u64; 4]),
        /// A display event, with whether a head shows the driven output.
        Event(bool),
        /// A new output for a head.
        Output(u64, u64),
        /// The free of the context.
        Free,
        /// A new context.
        Allocate,
        /// A flip of head 1 that waits for an event.
        Wait,
    }
    use Step::{Allocate, Call, Event, Free, Output, Wait};
    let clock = || (2_000, Call([0x108, 1, 3, 1]));
    let off = || (3_000, Call([0x108, 1, 4, 1]));
    let on = |tick| (tick, Call([0x108, 1, 2, 1]));
    let mode = |tick, head, mode| (tick, Call([0x101, head, mode, 0]));
    // Each row: the steps with their ticks, the tick and the head of the
    // flip, and whether lv1 can mark it as late.
    let rows = [
        ("the video mode", vec![], BLANK - 1, 1, false),
        ("off", vec![off()], BLANK - 1, 1, false),
        ("off, at a blank", vec![off()], BLANK, 1, true),
        ("off, head 0", vec![off()], BLANK, 0, false),
        (
            "off, mode 4",
            vec![off(), mode(3_001, 0, 2), mode(3_002, 1, 4), off()],
            BLANK,
            1,
            false,
        ),
        ("on again", vec![off(), on(4_000)], BLANK - 1, 1, false),
        (
            "on after a blank",
            vec![off(), on(BLANK)],
            BLANK + 1,
            1,
            true,
        ),
        (
            "on after a blank, with an event",
            vec![off(), on(BLANK), (BLANK + P, Event(true))],
            BLANK + P + 1,
            1,
            false,
        ),
        (
            "a flip mode after a blank",
            vec![off(), mode(BLANK, 1, 2)],
            BLANK + 1,
            1,
            true,
        ),
        ("the clock", vec![clock()], BLANK - 1, 1, false),
        ("the clock, at a blank", vec![clock()], BLANK, 1, true),
        (
            "an event of the clock",
            vec![clock(), (2_000 + P, Event(true))],
            BLANK + P - 1,
            1,
            false,
        ),
        (
            "the blank after an event of the clock",
            vec![clock(), (2_000 + P, Event(true))],
            BLANK + P,
            1,
            true,
        ),
        (
            "an event that no head shows",
            vec![(BLANK, Event(false))],
            BLANK + 1,
            1,
            true,
        ),
        (
            "an event of the clock that no head shows",
            vec![clock(), (2_000 + P, Event(false))],
            BLANK + P - 1,
            1,
            true,
        ),
        (
            "an event of the clock after a missed blank",
            vec![
                (BLANK, Event(false)),
                (BLANK + 1, Call([0x108, 1, 3, 1])),
                (BLANK + 1 + P, Event(true)),
            ],
            BLANK + 2 * P - 1,
            1,
            false,
        ),
        (
            "the clock, with no context",
            vec![clock(), (3_000, Free), (4_000, Allocate)],
            BLANK - 1,
            1,
            true,
        ),
        (
            "no head for a time with no blank",
            vec![(10, Output(1, 0)), (20, Output(1, 1))],
            BLANK - 1,
            1,
            false,
        ),
        (
            "a new context",
            vec![(10, Free), (BLANK, Allocate)],
            BLANK + 1,
            1,
            false,
        ),
        (
            "the video mode again with no context",
            vec![(10, Free), on(20), (BLANK, Allocate)],
            BLANK + 1,
            1,
            false,
        ),
        (
            "off and on with no context",
            vec![(10, Free), off(), on(BLANK), (BLANK, Allocate)],
            BLANK + 1,
            1,
            true,
        ),
        (
            "no head for a time with no context",
            vec![
                (10, Free),
                (20, Output(1, 0)),
                (BLANK, Output(1, 1)),
                (BLANK, Allocate),
            ],
            BLANK + 1,
            1,
            true,
        ),
        (
            "no head at the free of the context",
            vec![
                (10, Output(1, 0)),
                (20, Free),
                (BLANK, Output(1, 1)),
                (BLANK, Allocate),
            ],
            BLANK + 1,
            1,
            true,
        ),
        (
            "off and on with a waiting flip and no context",
            vec![(5, Wait), (10, Free), off(), on(4_000), (5_000, Allocate)],
            BLANK - 1,
            1,
            false,
        ),
        (
            "the clock with a waiting flip and no context",
            vec![(5, Wait), clock(), (3_000, Free), (4_000, Allocate)],
            BLANK - 1,
            1,
            false,
        ),
        (
            "the clock with a waiting flip and no context, at a blank",
            vec![(5, Wait), clock(), (3_000, Free), (4_000, Allocate)],
            BLANK,
            1,
            true,
        ),
    ];
    for (name, steps, tick, head, late) in rows {
        let mut state = opened();
        for (tick, step) in steps {
            match step {
                Call([r4, r5, r6, r7]) => {
                    let inputs = [0, r4, r5, r6, r7];
                    assert_eq!(run(&mut state, GPU_CONTEXT_ATTRIBUTE, tick, &inputs), 0);
                }
                Event(has_head) => {
                    let head = has_head.then_some(1);
                    for change in after_event(head, GuestTicks::new(tick), &state) {
                        state.apply(change);
                    }
                }
                Wait => {
                    let mut flips = state.flips().clone();
                    flips.heads[1].next = 0;
                    state.apply(GpuChange::FlipsSet(flips));
                }
                Output(head, output) => {
                    let inputs = [1, head, output];
                    assert_eq!(run(&mut state, GPU_ATTRIBUTE, tick, &inputs), 0);
                }
                Free => state.apply(GpuChange::ContextFreed { slot: 0 }),
                Allocate => {
                    for change in display_event::start(&state, GuestTicks::new(tick)) {
                        state.apply(change);
                    }
                    state.apply(context(0));
                }
            }
            // After the events stop, only this value can show a missed blank.
            let frequency = state.display_frequency();
            if !state.events_have_work(None) && !frequency.video_mode_runs() {
                assert!(frequency.blank_missed, "{name}, after the step at {tick}");
            }
        }
        // The flip names a buffer that the context does not hold.
        let flip = [FIRST_CONTEXT, 0x102, head, 0x8000_0000];
        let answer = answer(&state, GPU_CONTEXT_ATTRIBUTE, tick, &flip);
        let refused = match answer {
            HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput { what, .. }) => {
                Some(what.thing)
            }
            HypercallDisposition::Answered(_) => None,
            other => panic!("{name}: {other:?}"),
        };
        let missing = "a flip in flip mode 2 after a vertical blank with no display event: bits \
                       12 and 13 of GPU register 0x600808, the scan position of the output, \
                       decide which display event completes it";
        assert_eq!(refused, late.then_some(missing), "{name}");
    }
}

#[test]
fn the_clock_keeps_its_phase_while_the_partition_has_no_context() {
    let mut state = opened();
    run(&mut state, GPU_CONTEXT_ATTRIBUTE, 40, &[0, 0x108, 1, 3, 1]);
    let second = display_event::start(&state, GuestTicks::new(2 * P));
    assert_eq!(second, [], "the events run");
    state.apply(GpuChange::ContextFreed { slot: 0 });
    assert_eq!(next(&state), None);
    // Each row: the time of the new context and of the next event.
    let rows = [(50, 40 + P), (40 + P, 40 + 2 * P), (30 + 5 * P, 40 + 5 * P)];
    for (tick, event) in rows {
        let mut state = state.clone();
        for change in display_event::start(&state, GuestTicks::new(tick)) {
            state.apply(change);
        }
        state.apply(context(1));
        assert_eq!(next(&state), Some(event), "{tick}");
        // The video mode starts at the context.
        run(
            &mut state,
            GPU_CONTEXT_ATTRIBUTE,
            tick,
            &[0, 0x108, 1, 2, 1],
        );
        assert_eq!(next(&state), Some(tick + P), "{tick}");
        assert!(state.display_frequency().blank_missed, "{tick}");
    }
}

#[test]
fn a_new_open_gives_the_frequencies_of_the_open() {
    let mut state = opened();
    run(&mut state, GPU_CONTEXT_ATTRIBUTE, 40, &[0, 0x108, 1, 3, 1]);
    let (open, regions) = (state.gpu_open(), state.regions());
    let (open, regions) = (open.expect("an open"), regions.expect("its regions"));
    state.apply(GpuChange::Opened { open, regions });
    assert_eq!(state.display_frequency(), GpuDisplayFrequency::default());
}

#[test]
fn a_display_frequency_sync_term_lane_vector_golden() {
    let frequency = |numbers, source, on| GpuDisplayFrequency {
        numbers,
        source,
        on,
        blank_missed: false,
    };
    let clock = |tick| GpuEventSource::Clock(Some(GuestTicks::new(tick)));
    let open = [[2; 2]; 2];
    let missed = GpuDisplayFrequency {
        blank_missed: true,
        ..GpuDisplayFrequency::default()
    };
    let numbers = [(1, 0, 2), (1, 1, 2), (1, 2, 2), (1, 3, 2)];
    let with = |lanes: &[(u8, u64, u64)]| [&[(0, 0, 1)], &numbers[..], lanes].concat();
    // Each row: the value, and the field, the slot and the value of each
    // lane.
    let rows = [
        (GpuDisplayFrequency::default(), vec![]),
        (missed, with(&[(5, 0, 1), (6, 0, 1)])),
        (frequency(open, GpuEventSource::VideoMode, false), with(&[])),
        (
            frequency(open, clock(77), true),
            with(&[(2, 0, 1), (3, 0, 1), (4, 0, 77), (5, 0, 1)]),
        ),
        (
            frequency(open, GpuEventSource::Clock(None), false),
            with(&[(2, 0, 1)]),
        ),
        (
            frequency([[1, 3], [4, 2]], GpuEventSource::VideoMode, true),
            vec![
                (0, 0, 1),
                (1, 0, 1),
                (1, 1, 3),
                (1, 2, 4),
                (1, 3, 2),
                (5, 0, 1),
            ],
        ),
    ];
    for (value, lanes) in rows {
        let mut state = GpuState::default();
        state.apply(GpuChange::DisplayFrequencySet(value));
        let term = lanes.iter().fold(0u128, |sum, &(field, slot, lane)| {
            sum.wrapping_add(contribution(LaneIndex::new(231, 0, field, slot), lane))
        });
        assert_eq!(state.sync_term(), term, "{value:?}");
        // The time of the next video blank adds its term to each of these.
        state.apply(GpuChange::DisplayEventDue(Some(GuestTicks::new(88))));
        let with_blank = [(0, 1), (1, 88)].iter().fold(term, |sum, &(field, lane)| {
            sum.wrapping_add(contribution(LaneIndex::new(229, 0, field, 0), lane))
        });
        assert_eq!(state.sync_term(), with_blank, "{value:?}, with a blank");
    }
}
