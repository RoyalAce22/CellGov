//! Owns the render thread and restores stderr when the display stops.

use super::frame::{
    compose_frame, counting, osc_progress, plain_counting_line, plain_indeterminate_line,
    plain_line, FrameCtx,
};
use super::state::{ProgressState, Snapshot};
use super::task::Task;
use crate::caps::{RenderMode, TermCaps};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// EWMA time constant for the rate, in seconds.
const RATE_TAU_SECS: f64 = 2.0;
const TICK: Duration = Duration::from_millis(100);
/// Maximum wait for the render thread before the panic hook restores the terminal.
const PANIC_DRAIN: Duration = Duration::from_millis(250);

const HIDE_CURSOR: &[u8] = b"\x1b[?25l";
/// The restore the non-unwinding paths write: cursor back, taskbar
/// state cleared, and a newline off the frame's last line.
const RESTORE: &[u8] = b"\x1b[?25h\x1b]9;4;0\x07\n";

/// Stop/exit handshake between a bar and its render thread.
#[derive(Debug, Default)]
struct StopFlags {
    /// The bar asked the render thread to stop.
    stop: bool,
    /// The render thread has left its loop and written its last byte.
    exited: bool,
}

/// The [`StopFlags`] handshake, shared with the panic hook's registry.
#[derive(Debug, Default)]
struct BarStop {
    flags: Mutex<StopFlags>,
    cv: Condvar,
}

impl BarStop {
    fn lock(&self) -> std::sync::MutexGuard<'_, StopFlags> {
        self.flags
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn request_stop(&self) {
        self.lock().stop = true;
        self.cv.notify_all();
    }

    /// Sleep one tick, or until a stop is requested. Reports whether
    /// this is the last tick.
    fn wait_tick(&self) -> bool {
        let mut guard = self.lock();
        // Check the stop flag before waiting because a condition variable does not queue notifications.
        if !guard.stop {
            guard = self
                .cv
                .wait_timeout(guard, TICK)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
        guard.stop
    }

    fn mark_exited(&self) {
        self.lock().exited = true;
        self.cv.notify_all();
    }

    /// Wait up to `timeout` for the render thread to leave its loop.
    ///
    /// An elapsed-time check avoids overflow in the panic hook.
    fn wait_for_exit(&self, timeout: Duration) {
        let mut guard = self.lock();
        let start = Instant::now();
        while !guard.exited {
            let left = timeout.saturating_sub(start.elapsed());
            if left.is_zero() {
                break;
            }
            guard = self
                .cv
                .wait_timeout(guard, left)
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .0;
        }
    }
}

/// Takes each threshold line that a bar writes.
static LINE_COPY: OnceLock<fn(&str)> = OnceLock::new();

/// Gives `copy` each line that a [`RenderMode::Plain`] bar writes from here
/// on, without its line end.
///
/// The render thread calls `copy`. The first call of this function in a
/// process sets `copy`, and later calls change nothing.
pub fn copy_plain_lines(copy: fn(&str)) {
    let _ = LINE_COPY.set(copy);
}

/// Marks a cursor and taskbar restore as pending.
/// The first thread that swaps this to `false` owns the restore.
static BAR_ACTIVE: AtomicBool = AtomicBool::new(false);

/// Lets the panic hook signal the one live render thread.
/// A panic while the caller holds this lock would deadlock the hook.
static LIVE_BAR: Mutex<Option<Arc<BarStop>>> = Mutex::new(None);

fn live_bar_slot() -> std::sync::MutexGuard<'static, Option<Arc<BarStop>>> {
    LIVE_BAR
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Restores the terminal before the previous panic hook prints.
fn install_panic_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            quiesce_for_panic();
            prev(info);
        }));
    });
}

/// Registers the non-unwinding Ctrl-C cleanup.
/// The handler can run during a render tick, so [`quiesce_for_panic`] bounds its wait.
fn install_interrupt_hook() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let installed = ctrlc::set_handler(|| crate::interrupt::exit_interrupted());
        if let Err(e) = installed {
            let mut err = std::io::stderr();
            let _ = writeln!(
                err,
                "cellgov: no Ctrl-C handler installed ({e}); an interrupted bar \
                 leaves the cursor hidden"
            );
        }
    });
}

/// Stop the live bar and restore the terminal.
///
/// Call before an exit that skips [`ProgressBar`]'s destructor.
/// Repeated calls are safe. The bar's owner still joins the render thread.
pub fn release_terminal() {
    quiesce_for_panic();
}

/// Stop the render thread and restore the terminal, before the
/// previous hook prints.
///
/// The wait is bounded because the render thread itself can panic.
fn quiesce_for_panic() {
    let live = live_bar_slot().take();
    let stalled = live.is_some_and(|stop| {
        stop.request_stop();
        stop.wait_for_exit(PANIC_DRAIN);
        !stop.lock().exited
    });
    let mut err = std::io::stderr();
    if BAR_ACTIVE.swap(false, Ordering::Relaxed) {
        let _ = err.write_all(RESTORE);
    }
    if stalled {
        let _ = writeln!(
            err,
            "cellgov: the progress render thread did not stop within {} ms; \
             the output below may be overwritten",
            PANIC_DRAIN.as_millis(),
        );
    }
    let _ = err.flush();
}

/// A live progress display that owns stderr until teardown.
///
/// Termination that bypasses the interrupt and panic hooks can leave the cursor hidden.
pub struct ProgressBar {
    state: Arc<ProgressState>,
    stop: Arc<BarStop>,
    handle: Option<std::thread::JoinHandle<()>>,
    caps: TermCaps,
    /// [`Self::finish`] or [`Self::abort`] already ran, so [`Drop`]
    /// has nothing left to do.
    torn_down: bool,
    restore_out: Box<dyn Write + Send + Sync>,
}

impl ProgressBar {
    /// Starts a progress display, or returns a bar without a render thread in [`RenderMode::Off`].
    ///
    /// A [`Task::streaming`] task caps the mode at [`RenderMode::Plain`].
    pub fn start(caps: TermCaps, task: &'static Task, label: &str) -> Self {
        let caps = if task.streaming {
            caps.capped_at_plain()
        } else {
            caps
        };
        let state = Arc::new(ProgressState::new());
        let stop = Arc::new(BarStop::default());
        let handle = match caps.mode {
            RenderMode::Off => None,
            mode => {
                install_panic_hook();
                if mode == RenderMode::Ansi {
                    install_interrupt_hook();
                    BAR_ACTIVE.store(true, Ordering::Relaxed);
                    // Hide the cursor on the thread that sets `BAR_ACTIVE`. The hide is then on
                    // the stream before a teardown of this bar restores the cursor.
                    let mut err = std::io::stderr();
                    let _ = err.write_all(HIDE_CURSOR);
                    let _ = err.flush();
                }
                // Release the slot lock before asserting so the panic hook can signal the current bar.
                debug_assert!(
                    live_bar_slot().is_none(),
                    "one live bar per process: a second bar leaves the first's \
                     render thread unreachable from the panic hook"
                );
                // Register the stop flag before spawn so the panic hook can find it.
                live_bar_slot().replace(Arc::clone(&stop));
                let st = Arc::clone(&state);
                let sp = Arc::clone(&stop);
                let label = label.to_string();
                Some(std::thread::spawn(move || {
                    render_loop(&st, &sp, caps, task, &label);
                }))
            }
        };
        Self {
            state,
            stop,
            handle,
            caps,
            torn_down: false,
            restore_out: Box::new(std::io::stderr()),
        }
    }

    /// Runs `work` and joins any render thread before returning.
    ///
    /// Wait until this returns to write the result or error to stderr.
    ///
    /// # Errors
    ///
    /// Returns the error of `work`, unchanged.
    pub fn run<T, E>(
        caps: TermCaps,
        task: &'static Task,
        label: &str,
        work: impl FnOnce(&ProgressState) -> Result<T, E>,
    ) -> Result<T, E> {
        Self::start(caps, task, label).run_work(work)
    }

    fn run_work<T, E>(self, work: impl FnOnce(&ProgressState) -> Result<T, E>) -> Result<T, E> {
        let sink = self.sink();
        let result = work(&sink);
        match result {
            Ok(_) => self.finish(),
            Err(_) => self.abort(),
        }
        result
    }

    /// The sink to hand to the instrumented code.
    #[must_use]
    pub fn sink(&self) -> Arc<ProgressState> {
        Arc::clone(&self.state)
    }

    fn stop_thread(&mut self) {
        if let Some(h) = self.handle.take() {
            self.stop.request_stop();
            let _ = h.join();
        }
        let mut slot = live_bar_slot();
        if slot.as_ref().is_some_and(|s| Arc::ptr_eq(s, &self.stop)) {
            *slot = None;
        }
    }

    /// Claims the ANSI restore sequence through [`BAR_ACTIVE`], if it is pending.
    fn restore_sequence(&self, error: bool) -> Option<String> {
        if self.caps.mode != RenderMode::Ansi || !BAR_ACTIVE.swap(false, Ordering::Relaxed) {
            return None;
        }
        let mut out = String::from("\x1b[?25h");
        if error {
            out.push_str(&osc_progress(2, None));
        }
        out.push_str(&osc_progress(0, None));
        Some(out)
    }

    fn restore_terminal(&mut self, error: bool) {
        if let Some(seq) = self.restore_sequence(error) {
            let _ = self.restore_out.write_all(seq.as_bytes());
            let _ = self.restore_out.flush();
        }
    }

    /// Graceful teardown after successful work: final frame, cursor
    /// restored, taskbar state cleared.
    pub fn finish(mut self) {
        self.state.finished.store(true, Ordering::Relaxed);
        self.stop_thread();
        self.restore_terminal(false);
        self.torn_down = true;
    }

    /// Teardown after a failure: error state to the taskbar, then
    /// cleared, cursor restored, bar left on screen above the error
    /// message the caller is about to print.
    pub fn abort(mut self) {
        self.stop_thread();
        self.restore_terminal(true);
        self.torn_down = true;
    }
}

impl Drop for ProgressBar {
    fn drop(&mut self) {
        if self.torn_down {
            return;
        }
        self.stop_thread();
        self.restore_terminal(false);
    }
}

/// One tick's inputs to the plain-mode threshold decision.
struct PlainDue {
    /// Zero until the caller declares its denominator.
    total_amount: u64,
    /// The task wrote no plain line yet.
    first: bool,
    /// The render loop breaks after this tick.
    ending: bool,
    /// Tenths of the high-water ratio this tick sees.
    decile: u64,
    /// The decile the last written line reported.
    last_decile: u64,
    /// Time since the last written line.
    since_last: Duration,
}

const PLAIN_SILENCE: Duration = Duration::from_secs(10);

/// Whether this tick writes a plain-mode threshold line.
///
/// - A measured task also speaks on its first tick and its last, so
///   one that never crosses a decile still prints.
/// - A phase with no denominator answers the silence budget alone.
fn plain_due(t: &PlainDue) -> bool {
    t.since_last >= PLAIN_SILENCE
        || (t.total_amount > 0 && (t.first || t.ending || t.decile > t.last_decile))
}

/// Seconds until `done` reaches `total` at `rate`, or `None` when there
/// is nothing to predict:
///
/// - no denominator;
/// - a rate at or under the unit's floor;
/// - less than a second elapsed, so no rate exists yet;
/// - a run at or past its finish line.
fn eta_secs(elapsed: Duration, rate: f64, floor: f64, done: u64, total: u64) -> Option<u64> {
    if elapsed.as_secs() < 1 || rate <= floor || total == 0 || done >= total {
        return None;
    }
    Some(((total - done) as f64 / rate).ceil() as u64)
}

fn render_loop(state: &ProgressState, stop: &BarStop, caps: TermCaps, task: &Task, label: &str) {
    let mut err = std::io::stderr();
    let mut lp = RenderLoop::new(caps, task, label);

    loop {
        let stopped = stop.wait_tick();
        // Check for completion first so the closing frame samples counters after the check.
        let ending = stopped || state.finished.load(Ordering::Relaxed);
        let snap = state.snapshot();
        let now = Instant::now();
        let (elapsed, eta) = lp.sample(&snap, now);
        match caps.mode {
            RenderMode::Ansi => lp.write_ansi_tick(&mut err, &snap, elapsed, eta),
            RenderMode::Plain | RenderMode::Off => {
                lp.write_plain_tick(&mut err, &snap, now, ending, elapsed);
            }
        }
        lp.tick_n += 1;
        if ending {
            break;
        }
    }

    if caps.mode == RenderMode::Ansi && state.finished.load(Ordering::Relaxed) {
        lp.write_final_frame(&mut err, &state.snapshot());
    }

    stop.mark_exited();
}

/// The spinner's frames, one per tick.
const SPINNER_FRAMES: [char; 4] = ['|', '/', '-', '\\'];

/// What the render loop carries from one tick to the next.
struct RenderLoop<'a> {
    caps: TermCaps,
    task: &'a Task,
    label: &'a str,
    start: Instant,
    /// True until a frame allocates its lines.
    first: bool,
    /// Monotonic high-water fill ratio.
    hi_ratio: f64,
    /// Smoothed amount per second.
    rate: f64,
    prev_advanced: u64,
    prev_t: Instant,
    /// The OSC progress state the last tick wrote.
    last_osc: Option<(u8, Option<u8>)>,
    last_plain: Instant,
    last_plain_decile: u64,
    first_plain: bool,
    tick_n: usize,
}

impl<'a> RenderLoop<'a> {
    fn new(caps: TermCaps, task: &'a Task, label: &'a str) -> Self {
        let start = Instant::now();
        Self {
            caps,
            task,
            label,
            start,
            first: true,
            hi_ratio: 0.0,
            rate: 0.0,
            prev_advanced: 0,
            prev_t: start,
            last_osc: None,
            last_plain: Instant::now(),
            last_plain_decile: 0,
            first_plain: true,
            tick_n: 0,
        }
    }

    /// Fold this tick's snapshot into the rate and the ratio; returns the
    /// time since the bar started and the ETA.
    fn sample(&mut self, snap: &Snapshot, now: Instant) -> (Duration, Option<u64>) {
        // Exclude a resumed transfer's preset from the rate sample.
        let dt = now.duration_since(self.prev_t).as_secs_f64().max(1e-3);
        let advanced = snap.advanced();
        let inst = (advanced.saturating_sub(self.prev_advanced)) as f64 / dt;
        let alpha = (dt / RATE_TAU_SECS).min(1.0);
        self.rate = alpha * inst + (1.0 - alpha) * self.rate;
        self.prev_advanced = advanced;
        self.prev_t = now;

        let ratio = if snap.total_amount > 0 {
            (snap.done_amount as f64 / snap.total_amount as f64).clamp(0.0, 1.0)
        } else {
            0.0
        };
        self.hi_ratio = self.hi_ratio.max(ratio);

        let elapsed = self.start.elapsed();
        let eta = eta_secs(
            elapsed,
            self.rate,
            self.task.unit.eta_rate_floor(),
            snap.done_amount,
            snap.total_amount,
        );
        (elapsed, eta)
    }

    fn write_ansi_tick(
        &mut self,
        err: &mut std::io::Stderr,
        snap: &Snapshot,
        elapsed: Duration,
        eta: Option<u64>,
    ) {
        let frame = compose_frame(
            snap,
            &FrameCtx {
                task: self.task,
                label: self.label,
                width: self.caps.width,
                color: self.caps.color,
                first: self.first,
                ratio: self.hi_ratio,
                rate: self.rate,
                eta,
                elapsed_secs: elapsed.as_secs(),
                spinner: SPINNER_FRAMES[self.tick_n % SPINNER_FRAMES.len()],
                done: false,
            },
        );
        let _ = err.write_all(frame.as_bytes());
        let osc = if snap.phase == self.task.measured && snap.total_amount > 0 {
            (1u8, Some((self.hi_ratio * 100.0).floor() as u8))
        } else {
            (3u8, None)
        };
        if self.last_osc != Some(osc) {
            let _ = err.write_all(osc_progress(osc.0, osc.1).as_bytes());
            self.last_osc = Some(osc);
        }
        let _ = err.flush();
        self.first = false;
    }

    fn write_plain_tick(
        &mut self,
        err: &mut std::io::Stderr,
        snap: &Snapshot,
        now: Instant,
        ending: bool,
        elapsed: Duration,
    ) {
        let decile = (self.hi_ratio * 10.0).floor() as u64;
        let due = plain_due(&PlainDue {
            total_amount: snap.total_amount,
            first: self.first_plain,
            ending,
            decile,
            last_decile: self.last_plain_decile,
            since_last: now.duration_since(self.last_plain),
        });
        if self.caps.mode != RenderMode::Plain || !due {
            return;
        }
        let line = if snap.total_amount > 0 {
            plain_line(snap, self.task, self.hi_ratio)
        } else if counting(snap, self.task) {
            plain_counting_line(snap, self.task, self.rate, elapsed.as_secs())
        } else {
            plain_indeterminate_line(snap, self.task)
        };
        let _ = writeln!(err, "{line}");
        if let Some(copy) = LINE_COPY.get() {
            copy(&line);
        }
        self.first_plain = false;
        self.last_plain = now;
        self.last_plain_decile = decile;
    }

    /// Shows the completed bar when the total is known, even after the measured phase.
    /// Without a total, line 2 reads `= done`.
    fn write_final_frame(&self, err: &mut std::io::Stderr, snap: &Snapshot) {
        let frame = compose_frame(
            snap,
            &FrameCtx {
                task: self.task,
                label: self.label,
                width: self.caps.width,
                color: self.caps.color,
                first: self.first,
                ratio: 1.0,
                rate: self.rate,
                eta: None,
                elapsed_secs: self.start.elapsed().as_secs(),
                spinner: '=',
                done: true,
            },
        );
        let _ = err.write_all(frame.as_bytes());
        let _ = err.flush();
    }
}

#[cfg(test)]
#[path = "tests/bar_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/interrupt_tests.rs"]
mod interrupt_tests;

#[cfg(test)]
#[path = "tests/eta_tests.rs"]
mod eta_tests;

#[cfg(test)]
#[path = "tests/run_tests.rs"]
mod run_tests;
