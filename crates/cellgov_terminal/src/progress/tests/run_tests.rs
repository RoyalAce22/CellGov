//! `ProgressBar::run`: the bar is live while the work runs and down
//! before the result comes back, on either outcome; an `Ok` finishes
//! the bar and an `Err` aborts it.
//!
//! Every bar here renders in `Plain` with no totals emitted, or in
//! `Off`, so no render thread writes to the harness's stderr.

use super::*;
use crate::progress::serial::serial;
use crate::progress::task::Unit;

const QUIET: Task = Task {
    verb: "Verifying",
    tag: "verify",
    phases: &["hashing"],
    measured: 0,
    unit: Unit::Bytes,
    items: "files",
    streaming: false,
};

fn plain() -> TermCaps {
    TermCaps {
        mode: RenderMode::Plain,
        color: false,
        width: 80,
    }
}

#[test]
fn run_returns_the_work_value_with_the_bar_already_down() {
    let _s = serial();
    let result: Result<u32, ()> = ProgressBar::run(plain(), &QUIET, "x.pkg", |_| {
        assert!(live_bar_slot().is_some(), "the bar is live during the work");
        Ok(7)
    });
    assert_eq!(result, Ok(7));
    assert!(live_bar_slot().is_none());
}

#[test]
fn run_returns_the_work_error_with_the_bar_already_down() {
    let _s = serial();
    let result: Result<(), &str> = ProgressBar::run(plain(), &QUIET, "x.pkg", |_| {
        assert!(live_bar_slot().is_some(), "the bar is live during the work");
        Err("refused")
    });
    assert_eq!(result, Err("refused"));
    assert!(live_bar_slot().is_none());
}

/// An `Off` bar starts no render thread and registers nothing, so the
/// tests below need no serial guard.
fn off() -> TermCaps {
    TermCaps {
        mode: RenderMode::Off,
        color: false,
        width: 80,
    }
}

#[test]
fn an_ok_result_finishes_the_bar() {
    let bar = ProgressBar::start(off(), &QUIET, "x.pkg");
    let state = bar.sink();
    let result: Result<(), ()> = bar.run_work(|_| Ok(()));
    assert_eq!(result, Ok(()));
    assert!(
        state.finished.load(Ordering::Relaxed),
        "an Ok result must take the finish teardown, which draws the bar at 100%"
    );
}

#[test]
fn an_err_result_aborts_the_bar_instead_of_finishing_it() {
    let bar = ProgressBar::start(off(), &QUIET, "x.pkg");
    let state = bar.sink();
    let result: Result<(), ()> = bar.run_work(|_| Err(()));
    assert_eq!(result, Err(()));
    assert!(
        !state.finished.load(Ordering::Relaxed),
        "an Err result must take the abort teardown, not draw a finished bar"
    );
}
