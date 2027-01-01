//! The log messages of the guest's calls.

use cellgov_core::{CallEvent, CallNumber, CallRecord, CallReturn, GapSite, ReservedRead, Runtime};
use cellgov_diag::{event, Event, Level, Outcome, Place, Thread};
use cellgov_event::UnitId;
use cellgov_log::{gap_line, CellError, Hypercall, SystemCall};
use cellgov_ps3_abi::lv2::syscall::{
    PPU_THREAD_EXIT, PROCESS_EXIT, PROCESS_EXIT2, UNRESOLVED_IMPORT,
};

use crate::{now, BootSink, Stream};

/// Reports the calls and the reads of a reserved region that the last step of
/// `rt` recorded.
///
/// Call it once for each step, after its commit or its refusal.
pub(crate) fn report_calls(rt: &Runtime, sink: &dyn BootSink) {
    for event in &rt.observations().calls {
        let (stream, level, at, event) = match event {
            CallEvent::Made(call) => made(call),
            CallEvent::Returned(end) => returned(rt, end),
            CallEvent::ReservedRead(read) => reserved_read(read),
        };
        sink.report(stream, level, at, event);
    }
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
        Some(number) => format!("{}, pc {}", name_of(number), pc_text(site.pc)),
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
        Outcome::Stubbed(_) if call.first_at_site => (Stream::Warnings, Level::Warn),
        Outcome::Handled | Outcome::Stubbed(_) | Outcome::Missing(_) => {
            (Stream::LogOnly, Level::Debug)
        }
    };
    let end = match call.result {
        Some(result) => format!("returned {}", result_text(call.number, result)),
        None if is_hypercall || is_exit(call.number) => "did not return".to_owned(),
        // The message of the return names this step.
        None => format!("did not return yet, from step {}", call.step),
    };
    let args = call.args.map(|arg| format!("0x{arg:x}")).join(" ");
    let (name, pc) = (name_of(call.number), pc_text(call.pc));
    let thread = thread_of(call.unit, call.thread);
    let caller = caller_text(thread);
    let event = match call.outcome.gap() {
        None => event!(
            "call",
            "{source}: {name} {end}: args {args}, pc {pc}, {caller}",
            source = source_of(call.number),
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

fn returned(rt: &Runtime, end: &CallReturn) -> (Stream, Level, Place, Event) {
    let thread = Thread::Unit(end.unit);
    let event = event!(
        "call_return",
        "{source}: {name} returned {result}: pc {pc}, {caller}, from step {made_at}",
        source = source_of(end.number),
        name = name_of(end.number),
        result = result_text(end.number, end.result),
        pc = pc_text(end.pc),
        caller = caller_text(thread),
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
    let caller = caller_text(Thread::Unit(read.unit));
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

fn source_of(number: CallNumber) -> &'static str {
    match number {
        CallNumber::System(_) => "lv2",
        CallNumber::Hypercall(_) => "lv1",
    }
}

/// Whether the call ends its thread, so that no return follows it.
fn is_exit(number: CallNumber) -> bool {
    matches!(
        number,
        CallNumber::System(PROCESS_EXIT | PROCESS_EXIT2 | PPU_THREAD_EXIT)
    )
}

/// The name and the number of a call: `sys_process_exit (22)`. A call with no
/// name is `system call 900` or `hypercall 1024`.
///
/// [`UNRESOLVED_IMPORT`] is no system call of LV2. CellGov's stub for an import
/// makes it.
fn name_of(number: CallNumber) -> String {
    let (kind, name, shown) = match number {
        CallNumber::System(UNRESOLVED_IMPORT) => {
            return format!("import stub ({UNRESOLVED_IMPORT})");
        }
        CallNumber::System(number) => {
            let call = SystemCall(number);
            ("system call", call.name(), call.to_string())
        }
        CallNumber::Hypercall(number) => {
            let call = Hypercall(number);
            ("hypercall", call.name(), call.to_string())
        }
    };
    if name.is_some() {
        shown
    } else {
        format!("{kind} {shown}")
    }
}

/// The r3 of a return. Only a system call returns an LV2 error code.
fn result_text(number: CallNumber, r3: u64) -> String {
    match (number, CellError::of_r3(r3)) {
        (CallNumber::System(_), Some(code)) => code.to_string(),
        _ => format!("0x{r3:x}"),
    }
}

fn pc_text(pc: Option<u64>) -> String {
    pc.map_or_else(|| "unknown".to_owned(), |pc| format!("0x{pc:x}"))
}

fn thread_of(unit: UnitId, hardware: Option<u8>) -> Thread {
    hardware.map_or(Thread::Unit(unit), Thread::Hardware)
}

fn caller_text(thread: Thread) -> String {
    match thread {
        Thread::Unit(unit) => format!("unit {}", unit.raw()),
        Thread::Hardware(thread) => format!("thread {thread}"),
    }
}

#[cfg(test)]
#[path = "tests/call_log_tests.rs"]
mod tests;
