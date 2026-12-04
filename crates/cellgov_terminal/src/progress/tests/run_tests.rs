//! Every bar here starts in `Plain` with no totals emitted, or in
//! `Off`, so no render thread writes to the harness's stderr. A bar
//! that stands in for `Ansi` writes its restore to a captured buffer.

use super::*;
use crate::progress::serial::serial;
use crate::progress::task::Unit;
use std::sync::PoisonError;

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

/// A restore stream whose bytes the test reads after the bar is gone.
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn an_err_result_flashes_the_error_taskbar_state_before_the_clear() {
    let _s = serial();
    let mut bar = ProgressBar::start(off(), &QUIET, "x.pkg");
    // Stand in for a live `Ansi` bar without spawning a render thread
    // that would write escape sequences past the harness.
    bar.caps.mode = RenderMode::Ansi;
    BAR_ACTIVE.store(true, Ordering::Relaxed);
    let out = Arc::new(Mutex::new(Vec::new()));
    bar.restore_out = Box::new(Captured(Arc::clone(&out)));

    let result: Result<(), ()> = bar.run_work(|_| Err(()));

    assert_eq!(result, Err(()));
    let written = out.lock().unwrap_or_else(PoisonError::into_inner).clone();
    assert_eq!(
        String::from_utf8_lossy(&written),
        "\x1b[?25h\x1b]9;4;2\x07\x1b]9;4;0\x07",
        "an Err result must take the abort teardown: cursor back, error \
         state, then clear; a dropped bar writes no error state"
    );
}
