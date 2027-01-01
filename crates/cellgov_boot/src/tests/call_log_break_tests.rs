//! The level and the text of the message about an invariant break.

use cellgov_lv2::{InvariantBreak, InvariantBreakReason};
use cellgov_mem::{ByteRange, GuestAddr};
use cellgov_ppu::PpuExecutionUnit;

use super::*;

/// A runtime whose last step has the call `sys_process_getpid` of unit 0, at
/// pc 4.
fn after_a_call_of_unit_0() -> Runtime {
    let mut mem = GuestMemory::new(0x1000);
    // li r11, 1 and sc.
    let code = [0x3960_0001u32, 0x4400_0002].map(u32::to_be_bytes).concat();
    let range = ByteRange::new(GuestAddr::new(0), code.len() as u64).expect("a range");
    mem.apply_commit(range, &code).expect("mapped");
    let mut rt = Runtime::new(mem, Budget::new(8), 8);
    rt.register_unit_with(PpuExecutionUnit::new);
    let mut step = rt.step().expect("a step");
    rt.commit_step(&mut step).expect("a commit");
    rt
}

fn taken_break(unit: Option<UnitId>, first_at_site: bool, in_answer: bool) -> HostInvariantBreak {
    HostInvariantBreak {
        unit,
        in_answer,
        broken: InvariantBreak {
            reason: InvariantBreakReason::Unspecified,
            site: "a.site",
            call: None,
            details: "path /a: b".to_owned(),
            first_at_site,
            is_reported: false,
        },
    }
}

#[test]
fn only_a_break_that_the_warning_about_its_call_names_is_a_detail_the_first_time() {
    let error = (Stream::Warnings, Level::Error);
    let detail = (Stream::LogOnly, Level::Debug);
    let stubbed = Outcome::Stubbed(TIMER);
    // The outcome of the call, whether the call is the first at its site, and
    // whether the host broke in its answer.
    let cases = [
        (Outcome::Handled, true, true, error),
        (stubbed, true, true, detail),
        (stubbed, true, false, error),
        (stubbed, false, true, error),
    ];
    for (outcome, first_at_site, in_answer, expected) in cases {
        let call = CallRecord {
            outcome,
            first_at_site,
            ..LV2_CALL
        };
        let taken = taken_break(Some(call.unit), true, in_answer);
        assert_eq!(break_level(&taken, Some(&call)), expected, "{call:?}");
    }
}

#[test]
fn an_invariant_break_is_an_error_the_first_time_at_its_site_and_names_its_thread() {
    let rt = Runtime::new(GuestMemory::new(16), Budget::new(1), 1);
    let unit = UnitId::new(3);
    let cases = [
        (true, Some(unit), (Stream::Warnings, Level::Error), "unit 3"),
        (false, Some(unit), (Stream::LogOnly, Level::Debug), "unit 3"),
        (
            true,
            None,
            (Stream::Warnings, Level::Error),
            "thread unknown",
        ),
    ];
    for (first_at_site, unit, expected, from) in cases {
        let taken = taken_break(unit, first_at_site, false);
        let (stream, level, at, event) = invariant_break(&rt, &taken);
        assert_eq!((stream, level), expected, "{taken:?}");
        assert_eq!(at.thread, unit.map(Thread::Unit));
        assert_eq!(
            text(&event),
            format!("lv2 host invariant break at a.site: path /a: b: {from}")
        );
    }

    let mut about = taken_break(Some(unit), true, false);
    about.broken.call = Some(CallNumber::System(22));
    about.broken.details = "has no dispatch handler".to_owned();
    let (.., event) = invariant_break(&rt, &about);
    assert_eq!(
        text(&event),
        "lv2 host invariant break at a.site: sys_process_exit (22) has no dispatch handler: unit 3"
    );

    // Only a call of the unit of the break gives its values and its place.
    let rt = after_a_call_of_unit_0();
    let place = |unit| {
        let taken = taken_break(Some(UnitId::new(unit)), true, false);
        let (.., at, event) = invariant_break(&rt, &taken);
        (at.pc, text(&event))
    };
    let (pc, message) = place(0);
    assert_eq!(pc, Some(4), "{message}");
    assert!(
        message.ends_with(", pc 0x4, unit 0") && message.contains(": sys_process_getpid (1) args "),
        "{message}"
    );
    assert_eq!(
        place(9),
        (
            None,
            "lv2 host invariant break at a.site: path /a: b: unit 9".to_owned()
        )
    );

    // The details of a break about the last call of the thread name that
    // call, so the source of that break omits the name.
    let values = "args 0x100 0x0 0x0 0x0 0x0 0x0 0x0 0xff, pc 0x10000, unit 3";
    let cases = [
        (None, format!("sys_timer_create (70) {values}")),
        (
            Some(CallNumber::System(22)),
            format!("sys_timer_create (70) {values}"),
        ),
        (Some(LV2_CALL.number), values.to_owned()),
    ];
    for (call, source) in cases {
        about.broken.call = call;
        assert_eq!(break_source(&about, Some(&LV2_CALL)), source, "{call:?}");
    }
}

#[test]
fn the_repeated_line_is_the_summary_after_the_lines_of_single_breaks() {
    let summary = "lv2 host invariant break at a.site: one (the first of 2)";
    let stderr = format!(
        "lv2 host invariant break at a.site: one: unit 1\n\
         lv2 host invariant break at b.site: two: unit 1\n\
         {summary}\n\
         BENCH_RESULT: steps=1\n"
    );
    assert_eq!(invariant_break_summary(&stderr), Some(summary));
    assert_eq!(invariant_break_summary("BENCH_RESULT: steps=1\n"), None);
}
