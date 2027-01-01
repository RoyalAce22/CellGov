//! The level and the text of the message about an invariant break.

use cellgov_lv2::{InvariantBreak, InvariantBreakReason};

use super::*;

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
