//! The log messages of the guest's calls, and the history of a run.

use cellgov_core::{
    CallEvent, CallNumber, CallRecord, CallReturn, FirstInvariantBreak, GapSite,
    HostInvariantBreak, ReservedRead, Runtime,
};
use cellgov_diag::{event, Event, Level, Outcome, Place, Thread};
use cellgov_event::UnitId;
use cellgov_log::{
    about_call, args_text, call_name, call_source, gap_line, is_exit, pc_text, result_text,
    thread_text, CallEnd, RecentCall, RecentCalls,
};
use cellgov_ps3_abi::lv2::syscall::TTY_WRITE;

use crate::{now, BootSink, Stream};

/// Reports what the last step of `rt` recorded: the calls, the reads of a
/// reserved region and the invariant breaks of the LV2 host. Each call then
/// goes into the history of `sink`.
///
/// Call it once for each step, after its commit or its refusal.
pub(crate) fn report_calls(rt: &Runtime, sink: &dyn BootSink) {
    let recent = sink.recent_calls();
    for event in &rt.observations().calls {
        let (stream, level, at, message) = match event {
            CallEvent::Made(call) => made(call),
            CallEvent::Returned(end) => returned(rt, end),
            CallEvent::ReservedRead(read) => reserved_read(read),
        };
        sink.report(stream, level, at, message);
        if let Some(recent) = recent {
            keep(recent, event, rt.steps_taken() as u64);
        }
    }
    for broken in &rt.observations().invariant_breaks {
        let (stream, level, at, message) = invariant_break(rt, broken);
        sink.report(stream, level, at, message);
    }
}

/// Reports the invariant breaks that no step of `rt` took. No later step gives
/// them again.
///
/// Call it when the run ends, and after work on the host between two steps.
pub(crate) fn report_pending_breaks(rt: &mut Runtime, sink: &dyn BootSink) {
    let breaks = rt.lv2_host().pending_invariant_breaks().iter();
    for broken in breaks.filter(|broken| !broken.is_reported) {
        let pending = HostInvariantBreak {
            unit: None,
            in_answer: false,
            broken: broken.clone(),
        };
        let (stream, level, at, message) = invariant_break(rt, &pending);
        sink.report(stream, level, at, message);
    }
    rt.lv2_host_mut().mark_pending_invariant_breaks_reported();
}

/// Puts the last step of `rt`, and `pc`, which it gives for `thread`, into the
/// history of `sink`.
pub(crate) fn note_pc(rt: &Runtime, sink: &dyn BootSink, thread: Thread, pc: Option<u64>) {
    let step = rt.steps_taken() as u64;
    match (sink.recent_calls(), pc) {
        (Some(recent), Some(pc)) => recent.at_pc(thread, pc, step),
        (Some(recent), None) => recent.at_step(step),
        (None, _) => {}
    }
}

/// Puts the call of `event` or its end, which the step `step` gave, into
/// `recent`.
fn keep(recent: &RecentCalls, event: &CallEvent, step: u64) {
    match event {
        CallEvent::Made(call) => {
            let end = match call.result {
                Some(result) => Some(CallEnd::Returned(result)),
                None if ends_with_no_return(call) => Some(CallEnd::NoReturn),
                None => None,
            };
            let made = RecentCall {
                number: call.number,
                thread: thread_of(call.unit, call.thread),
                step: call.step,
                pc: call.pc,
                args: call.args,
            };
            recent.made(made, end);
        }
        CallEvent::Returned(end) => {
            let returned = CallEnd::Returned(end.result);
            recent.end(Thread::Unit(end.unit), end.made_at, returned, step);
        }
        CallEvent::ReservedRead(_) => {}
    }
}

/// Whether no later step gives `call` a return.
fn ends_with_no_return(call: &CallRecord) -> bool {
    matches!(call.number, CallNumber::Hypercall(_)) || is_exit(call.number)
}

/// Reports each part that CellGov lacks and that the guest of `rt` asked for,
/// with the number of times.
pub fn report_gaps(rt: &Runtime, sink: &dyn BootSink) {
    let rows: Vec<Event> = rt
        .gap_sites()
        .map(|(site, count)| gap_row(site, count))
        .collect();
    if !rows.is_empty() {
        sink.note(now(rt), event!("gaps", "gaps:").with_rows(rows));
    }
}

fn gap_row(site: &GapSite, count: u64) -> Event {
    let from = match site.number {
        Some(number) => format!("{}, pc {}", call_name(number), pc_text(site.pc)),
        None => "read".to_owned(),
    };
    event!(
        "gap",
        "  {count:>8}x  {gap}: {from}",
        count,
        gap = gap_line(&site.gap),
        from,
    )
}

fn made(call: &CallRecord) -> (Stream, Level, Place, Event) {
    let is_hypercall = matches!(call.number, CallNumber::Hypercall(_));
    let (stream, level) = match call.outcome {
        // The refusal ends the run, and its text is on the terminal.
        Outcome::Missing(_) if is_hypercall => (Stream::LogOnly, Level::Fatal),
        Outcome::Missing(_) if call.first_at_site => (Stream::Warnings, Level::Error),
        // `report_dropped_text` gives the warning, with the reason.
        Outcome::Stubbed(_) if drops_text(call) => (Stream::LogOnly, Level::Debug),
        Outcome::Stubbed(_) if call.first_at_site => (Stream::Warnings, Level::Warn),
        Outcome::Handled | Outcome::Stubbed(_) | Outcome::Missing(_) => {
            (Stream::LogOnly, Level::Debug)
        }
    };
    let end = match call.result {
        Some(result) => format!("returned {}", result_text(call.number, result)),
        None if ends_with_no_return(call) => "did not return".to_owned(),
        // The message of the return names this step.
        None => format!("did not return yet, from step {}", call.step),
    };
    let args = args_text(&call.args);
    let (name, pc) = (call_name(call.number), pc_text(call.pc));
    let thread = thread_of(call.unit, call.thread);
    let caller = thread_text(thread);
    let event = match call.outcome.gap() {
        None => event!(
            "call",
            "{source}: {name} {end}: args {args}, pc {pc}, {caller}",
            source = call_source(call.number),
            name,
            end,
            args,
            pc,
            caller,
        ),
        Some(gap) => event!(
            "call_with_gap",
            "{gap}: {name} {end}: args {args}, pc {pc}, {caller}",
            gap = gap_line(&gap),
            name,
            end,
            args,
            pc,
            caller,
        ),
    };
    let at = Place {
        step: call.step,
        thread: Some(thread),
        pc: call.pc,
    };
    (stream, level, at, event)
}

/// Whether the stubbed `call` is a `sys_tty_write` whose text LV2 did not get.
///
/// LV2 refuses an argument wider than 32 bits before it reads the text, so such
/// a call lacks another part.
fn drops_text(call: &CallRecord) -> bool {
    let [channel, buffer, length, written, ..] = call.args;
    call.number == CallNumber::System(TTY_WRITE)
        && [channel, buffer, length, written]
            .iter()
            .all(|&argument| u32::try_from(argument).is_ok())
}

fn returned(rt: &Runtime, end: &CallReturn) -> (Stream, Level, Place, Event) {
    let thread = Thread::Unit(end.unit);
    let event = event!(
        "call_return",
        "{source}: {name} returned {result}: pc {pc}, {caller}, from step {made_at}",
        source = call_source(end.number),
        name = call_name(end.number),
        result = result_text(end.number, end.result),
        pc = pc_text(end.pc),
        caller = thread_text(thread),
        made_at = end.made_at,
    );
    let at = Place {
        thread: Some(thread),
        pc: end.pc,
        ..now(rt)
    };
    (Stream::LogOnly, Level::Debug, at, event)
}

fn reserved_read(read: &ReservedRead) -> (Stream, Level, Place, Event) {
    let (stream, level) = if read.first {
        (Stream::Warnings, Level::Warn)
    } else {
        (Stream::LogOnly, Level::Debug)
    };
    let caller = thread_text(Thread::Unit(read.unit));
    let event = event!(
        "reserved_read",
        "{gap}: read 0x0 from 0x{addr:x}: {len} bytes, {hits}x, {caller}",
        gap = gap_line(&read.gap),
        addr = read.read.addr,
        len = read.read.len,
        hits = read.read.hits,
        caller,
    );
    let at = Place::of_unit(read.step, read.unit, None);
    (stream, level, at, event)
}

/// The level of `taken`, when `call` is the last call of its unit in the step.
///
/// It is an error, because CellGov itself failed. It is a detail if an earlier
/// break had the same site, or if the warning about `call` names the part that
/// the host lacked. That warning does not name a break after the answer, such as
/// a child image that does not load.
fn break_level(taken: &HostInvariantBreak, call: Option<&CallRecord>) -> (Stream, Level) {
    let is_warned = |call: &CallRecord| call.first_at_site && call.outcome.gap().is_some();
    let is_reported = taken.in_answer && call.is_some_and(is_warned);
    if taken.broken.first_at_site && !is_reported {
        (Stream::Warnings, Level::Error)
    } else {
        (Stream::LogOnly, Level::Debug)
    }
}

/// The message of `taken`, with the last call of its unit in the step.
fn invariant_break(rt: &Runtime, taken: &HostInvariantBreak) -> (Stream, Level, Place, Event) {
    let HostInvariantBreak { unit, broken, .. } = taken;
    let mut calls = rt.observations().calls.iter().rev();
    let call = calls.find_map(|event| match event {
        CallEvent::Made(call) if Some(call.unit) == *unit => Some(call),
        _ => None,
    });
    let (stream, level) = break_level(taken, call);
    let event = event!(
        "lv2_invariant_break",
        "lv2 host invariant break at {site}: {detail}: {from}",
        site = broken.site,
        detail = about_call(broken.call, &broken.details),
        from = match (call, unit) {
            (Some(call), _) => format!(
                "{} args {}, pc {}, {}",
                call_name(call.number),
                args_text(&call.args),
                pc_text(call.pc),
                thread_text(thread_of(call.unit, call.thread)),
            ),
            (None, Some(unit)) => thread_text(Thread::Unit(*unit)),
            // A break of a thread's call can also come here, if a timer or a
            // device event fires before the runtime takes it.
            (None, None) => "thread unknown".to_owned(),
        },
    );
    let at = Place {
        thread: unit.map(Thread::Unit),
        pc: call.and_then(|call| call.pc),
        ..now(rt)
    };
    (stream, level, at, event)
}

/// The message of the first invariant break of a run.
pub fn first_invariant_break(first: &FirstInvariantBreak) -> Event {
    let FirstInvariantBreak { broken, count } = first;
    event!(
        "lv2_invariant_break",
        "lv2 host invariant break at {site}: {detail} (the first of {count})",
        site = broken.site,
        detail = about_call(broken.call, &broken.details),
        count = *count,
    )
}

/// The line of a run's `stderr` that has its [`first_invariant_break`], with the
/// count of its breaks. A line for a single break can come before it.
pub fn invariant_break_summary(stderr: &str) -> Option<&str> {
    let mut lines = stderr.lines().rev();
    lines.find(|line| line.contains("invariant break at"))
}

/// Warns that no text came from a `sys_tty_write` of `len` bytes at `buf`.
pub(crate) fn report_dropped_text(
    sink: &dyn BootSink,
    at: Place,
    buf: u64,
    len: u64,
    reason: &cellgov_mem::MemError,
) {
    let dropped = event!(
        "tty_dropped",
        "sys_tty_write: dropped {len} bytes at 0x{buf:x}: {reason}",
        len,
        buf,
        reason = reason.to_string(),
    );
    sink.warn(at, dropped);
}

fn thread_of(unit: UnitId, hardware: Option<u8>) -> Thread {
    hardware.map_or(Thread::Unit(unit), Thread::Hardware)
}

#[cfg(test)]
#[path = "tests/call_log_tests.rs"]
mod tests;
