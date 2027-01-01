//! The last calls and PCs of a run, which the log writes with a failure.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, TryLockError};

use cellgov_diag::{CallNumber, Level, Thread};

use crate::guest_call::{args_text, call_name, call_source, pc_text, result_text, thread_text};

/// How many ended calls a run keeps.
pub const RECENT_CALLS: usize = 64;
/// How many PCs a run keeps, for all of its threads together.
pub const RECENT_PCS: usize = 64;
/// How many PCs one line shows.
const PCS_IN_A_LINE: usize = 8;

/// A call of the guest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecentCall {
    /// The call.
    pub number: CallNumber,
    /// The caller.
    pub thread: Thread,
    /// The step that made the call.
    pub step: u64,
    /// The address of the `sc`.
    pub pc: Option<u64>,
    /// r3 to r10.
    pub args: [u64; 8],
}

/// How a call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEnd {
    /// It returned this r3.
    Returned(u64),
    /// It gives its caller no return: an exit, or a refused call.
    NoReturn,
    /// Its thread went on, and the run did not see the return.
    Missed,
    /// A thread went on that can be its thread or a new one.
    Unclear,
}

/// The last calls and PCs of one run, and each call that is still open.
///
/// The boot thread fills it. A panic and Ctrl-C can read it on another thread,
/// which is the reason for the lock. The boot holds the lock only while it
/// changes the lists, and a reader gives up after a bounded number of tries.
#[derive(Debug, Default)]
pub struct RecentCalls {
    /// The step count of the run. It has no lock, so each line of the log can
    /// have it.
    now: AtomicU64,
    state: Mutex<State>,
}

#[derive(Debug, Default)]
struct State {
    /// The ended calls, in the order of their ends, with the step of the end.
    ended: Last<(RecentCall, CallEnd, u64)>,
    /// The calls with no end, in the order of the calls.
    open: Vec<RecentCall>,
    pcs: Last<(Thread, u64)>,
    /// The last step that the run noted.
    step: u64,
    /// What the last [`Level::Error`] or [`Level::Fatal`] record had.
    in_error: Option<Mark>,
    /// What the last [`Level::Fatal`] record had.
    in_fatal: Option<Mark>,
}

/// The newest entries of a list, and the count of all of them.
#[derive(Debug)]
struct Last<T> {
    entries: VecDeque<T>,
    count: u64,
}

impl<T> Default for Last<T> {
    fn default() -> Self {
        Self {
            entries: VecDeque::new(),
            count: 0,
        }
    }
}

impl<T> Last<T> {
    fn push(&mut self, entry: T, most: usize) {
        if self.entries.len() == most {
            self.entries.pop_front();
        }
        self.entries.push_back(entry);
        self.count += 1;
    }

    /// The entries after the first `count` ones of the run.
    fn after(&self, count: u64) -> impl Iterator<Item = &T> {
        let new = usize::try_from(self.count - count).unwrap_or(usize::MAX);
        let old = self.entries.len().saturating_sub(new);
        self.entries.iter().skip(old)
    }

    /// Whether the list still has each entry after the first `count` ones.
    fn has_all_after(&self, count: u64) -> bool {
        self.count - count <= self.entries.len() as u64
    }
}

/// How far a run was.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Mark {
    calls: u64,
    pcs: u64,
    /// The number of open calls. A new one can change nothing else.
    open: usize,
    step: u64,
}

impl RecentCalls {
    fn change(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that the run took `step` steps. Each line of the log from here on
    /// has that number.
    pub fn at_step(&self, step: u64) {
        self.now.store(step, Ordering::Relaxed);
    }

    /// Notes that `thread` was at `pc` in the step `step`.
    pub fn at_pc(&self, thread: Thread, pc: u64, step: u64) {
        self.at_step(step);
        let mut state = self.change();
        state.pcs.push((thread, pc), RECENT_PCS);
        state.step = step;
    }

    /// Notes `call`, which ended with `end` in its own step, or which has no end
    /// yet.
    pub fn made(&self, call: RecentCall, end: Option<CallEnd>) {
        let mut state = self.change();
        // The runtime can answer a call in a later step than the call's own.
        state.step = state.step.max(call.step);
        match end {
            Some(end) => state.ended.push((call, end, call.step), RECENT_CALLS),
            None => state.open.push(call),
        }
    }

    /// Ends the open call that `thread` made in the step `made_at`, if there is
    /// one. It ended with `end` in the step `step`.
    pub fn end(&self, thread: Thread, made_at: u64, end: CallEnd, step: u64) {
        let mut state = self.change();
        state.step = step;
        let is_it = |open: &RecentCall| (open.thread, open.step) == (thread, made_at);
        if let Some(at) = state.open.iter().position(is_it) {
            let call = state.open.remove(at);
            state.ended.push((call, end, step), RECENT_CALLS);
        }
    }

    /// The whole history as lines, or `None` for a run that noted nothing.
    pub fn text(&self) -> Option<String> {
        match self.try_read() {
            Some(state) if state.is_empty() => None,
            Some(state) => Some(state.text(Mark::default())),
            None => Some(BUSY.to_owned()),
        }
    }

    /// The lines for a record of `level`, or `None` if such a record has no
    /// history.
    ///
    /// An error has the calls since the last error. A later record can be the
    /// only one that a filter keeps, so a record at [`Level::Fatal`] has the
    /// whole history.
    pub(crate) fn for_record(&self, level: Level) -> Option<String> {
        if !matches!(level, Level::Fatal | Level::Error) {
            return None;
        }
        let Some(mut state) = self.try_read() else {
            return Some(BUSY.to_owned());
        };
        if state.is_empty() {
            return None;
        }
        let now = state.mark();
        let last = match level {
            Level::Fatal => state.in_fatal.replace(now),
            _ => state.in_error,
        };
        state.in_error = Some(now);
        match last {
            Some(last) if last == now => Some(AS_ABOVE.to_owned()),
            Some(last) if level == Level::Error => Some(state.text(last)),
            _ => Some(state.text(Mark::default())),
        }
    }

    /// The state, or `None` if another thread keeps the lock. The thread that
    /// panics can be the one that holds it.
    fn try_read(&self) -> Option<MutexGuard<'_, State>> {
        const TRIES: usize = 10_000;
        for _ in 0..TRIES {
            match self.state.try_lock() {
                Ok(state) => return Some(state),
                Err(TryLockError::Poisoned(state)) => return Some(state.into_inner()),
                Err(TryLockError::WouldBlock) => std::thread::yield_now(),
            }
        }
        None
    }

    /// Runs `work` as a part of a change of the history.
    #[cfg(test)]
    pub(crate) fn inside_a_change(&self, work: impl FnOnce()) {
        let _state = self.change();
        work();
    }
}

const AS_ABOVE: &str = "recent calls: as above";
const BUSY: &str = "recent calls: in use";

impl State {
    fn mark(&self) -> Mark {
        Mark {
            calls: self.ended.count,
            pcs: self.pcs.count,
            open: self.open.len(),
            step: self.step,
        }
    }

    /// Whether the run noted nothing yet.
    fn is_empty(&self) -> bool {
        self.mark() == Mark::default()
    }

    /// The lines of what the run noted after `since`, and of each open call.
    ///
    /// The first line names the step of `since` only if no call after it is
    /// gone from the list.
    fn text(&self, since: Mark) -> String {
        let mut out = String::from("recent calls");
        if since != Mark::default() && self.ended.has_all_after(since.calls) {
            let _ = write!(out, " since step {}", since.step);
        }
        out.push(':');
        let mut calls = self.ended.after(since.calls).peekable();
        if calls.peek().is_none() {
            out.push_str(" none");
        }
        for (call, end, step) in calls {
            let end = match end {
                CallEnd::Returned(r3) => format!("returned {}", result_text(call.number, *r3)),
                CallEnd::NoReturn => "did not return".to_owned(),
                CallEnd::Missed => "return missed".to_owned(),
                CallEnd::Unclear => "return unclear".to_owned(),
            };
            push_call(&mut out, call, &format!(" {end}"));
            if *step != call.step {
                let _ = write!(out, " to {step}");
            }
        }
        if !self.open.is_empty() {
            out.push_str("\nno return seen:");
        }
        for call in &self.open {
            push_call(&mut out, call, "");
        }
        self.push_pcs(&mut out, since.pcs);
        out
    }

    /// Adds the PCs of each thread, oldest first.
    fn push_pcs(&self, out: &mut String, since: u64) {
        let new: Vec<(Thread, u64)> = self.pcs.after(since).copied().collect();
        let mut threads: Vec<Thread> = Vec::new();
        for (thread, _) in &new {
            if !threads.contains(thread) {
                threads.push(*thread);
            }
        }
        if !threads.is_empty() {
            out.push_str("\nrecent pcs:");
        }
        for thread in threads {
            let pcs = new.iter().filter(|(of, _)| *of == thread);
            let pcs: Vec<String> = pcs.map(|(_, pc)| format!("0x{pc:x}")).collect();
            for line in pcs.chunks(PCS_IN_A_LINE) {
                let _ = write!(out, "\n  {}: {}", thread_text(thread), line.join(" "));
            }
        }
    }
}

/// Adds the line of `call`, up to the step that made it.
fn push_call(out: &mut String, call: &RecentCall, end: &str) {
    let _ = write!(
        out,
        "\n  {}: {}{end}: args {}, pc {}, {}, step {}",
        call_source(call.number),
        call_name(call.number),
        args_text(&call.args),
        pc_text(call.pc),
        thread_text(call.thread),
        call.step,
    );
}

static OF_BOOT: OnceLock<RecentCalls> = OnceLock::new();

/// The history of the one boot that this process runs.
///
/// From the first call on, each record at [`Level::Error`] and
/// [`Level::Fatal`] in the log of the boot has this history.
pub fn recent_calls() -> &'static RecentCalls {
    OF_BOOT.get_or_init(RecentCalls::default)
}

/// The step count of the boot, or 0 before its first step.
pub(crate) fn step() -> u64 {
    let now = |recent: &RecentCalls| recent.now.load(Ordering::Relaxed);
    OF_BOOT.get().map_or(0, now)
}

/// The history for a record of `level`; see [`RecentCalls::for_record`].
pub(crate) fn for_record(level: Level) -> Option<String> {
    OF_BOOT.get()?.for_record(level)
}

#[cfg(test)]
#[path = "tests/recent_tests.rs"]
mod tests;
