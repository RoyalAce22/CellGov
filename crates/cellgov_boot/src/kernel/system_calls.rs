//! What the kernel returns for each system call of a program, and the text of
//! each `sys_tty_write`.
//!
//! A call can block, so calls often end in another order than they start. A
//! thread can also block on one hardware thread and continue on the other.
//! [`Caller`] therefore matches each return to its call.

use cellgov_diag::{event, CallNumber, Event, Level, Place, Thread};
use cellgov_exec::{ExecutionStepResult, ProblemStateEntry};
use cellgov_log::{is_exit, CallEnd, CellError, RecentCall, RecentCalls, SystemCall};
use cellgov_mem::GuestMemory;
use cellgov_ppu::mmu::vsid_of;
use cellgov_ppu::PpuExecutionUnit;
use cellgov_ps3_abi::hw::ppu_supervisor::MSR_PR;
use cellgov_ps3_abi::lv2::syscall::{PPU_THREAD_EXIT, TTY_WRITE};

use super::from_entry::KernelSystemCall;
use super::program_text::{program_text, ProgramText};
use crate::{BootSink, GuestStream, Stream};

/// The value `r3` that a system call returned, with its name if it is an error
/// code.
fn returned_text(r3: u64) -> String {
    match CellError::of_r3(r3) {
        Some(error) if (error.0 as i32) < 0 => error.to_string(),
        _ => format!("{r3:#x}"),
    }
}

/// The values that name the caller of a system call. The kernel restores
/// them when it returns to the program.
///
/// Each thread has its own stack, so they name the thread too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Caller {
    /// The address of the instruction after the `sc`.
    return_pc: u64,
    /// The stack pointer.
    r1: u64,
    /// The VSID of the segment that holds `r1`. It names the address space.
    vsid: u64,
}

/// A system call of a program that has no known return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OpenCall {
    call: KernelSystemCall,
    /// r3 to r10 at the call.
    args: [u64; 8],
    /// The hardware thread that made the call.
    thread: u8,
    /// The address of the instruction after the `sc`.
    return_pc: u64,
    r1: u64,
    r13: u64,
    /// See [`Caller::vsid`]. `None` when no SLB entry holds the segment.
    vsid: Option<u64>,
    /// Whether the kernel entered a program with the r13 and the VSID of this
    /// call after the call.
    entered_since: bool,
}

impl OpenCall {
    /// The `call` of `unit`, which hardware thread `thread` made in the step
    /// `result`, or `None` when supervisor code made the call.
    ///
    /// The interrupt of the call changes no general register
    /// [PPC-Book3 p:73 s:5.5.13].
    fn of_step(
        call: KernelSystemCall,
        thread: u8,
        unit: &PpuExecutionUnit,
        result: &ExecutionStepResult,
    ) -> Option<Self> {
        let interrupt = result.local_diagnostics.interrupt?;
        if interrupt.srr1 & MSR_PR == 0 {
            return None;
        }
        let state = unit.state();
        let r1 = state.gpr[1];
        Some(Self {
            call,
            args: std::array::from_fn(|index| state.gpr[3 + index]),
            thread,
            return_pc: interrupt.srr0,
            r1,
            r13: state.gpr[13],
            vsid: vsid_of(state.supervisor()?, r1),
            entered_since: false,
        })
    }

    fn caller(&self) -> Option<Caller> {
        Some(Caller {
            return_pc: self.return_pc,
            r1: self.r1,
            vsid: self.vsid?,
        })
    }

    /// Whether `r13` and `vsid` name the thread of this call. An r13 of 0
    /// names no thread, because a program sets r13 after its start.
    fn is_of_thread(&self, r13: u64, vsid: Option<u64>) -> bool {
        r13 != 0 && vsid.is_some() && (self.r13, self.vsid) == (r13, vsid)
    }

    /// Puts this call into the history of the run.
    fn keep(&self, recent: &RecentCalls) {
        let KernelSystemCall { number, pc, step } = self.call;
        let number = CallNumber::System(number);
        let call = RecentCall {
            number,
            thread: Thread::Hardware(self.thread),
            step: step as u64,
            pc: Some(pc),
            args: self.args,
        };
        recent.made(call, is_exit(number).then_some(CallEnd::NoReturn));
    }

    /// Gives this call its end, in the step `step`, in the history of the run.
    fn keep_end(&self, recent: &RecentCalls, end: CallEnd, step: usize) {
        let thread = Thread::Hardware(self.thread);
        recent.end(thread, self.call.step as u64, end, step as u64);
    }

    /// The event of this call, which ended with `end`.
    fn ended(&self, end: End) -> Event {
        let KernelSystemCall { number, pc, step } = self.call;
        let (call, end) = (SystemCall(number), end.text());
        let (r1, r13) = (self.r1, self.r13);
        match self.vsid {
            Some(vsid) => event!(
                "system_call_open",
                "system call {call}: {end}, pc 0x{pc:x}, step {step}, r1 0x{r1:x}, r13 0x{r13:x}, VSID 0x{vsid:x}",
                call,
                end,
                pc,
                step,
                r1,
                r13,
                vsid
            ),
            None => event!(
                "system_call_open",
                "system call {call}: {end}, pc 0x{pc:x}, step {step}, r1 0x{r1:x}, r13 0x{r13:x}, address space unknown",
                call,
                end,
                pc,
                step,
                r1,
                r13
            ),
        }
    }
}

/// What is known of the end of a call with no known return.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The run saw no return.
    NotSeen,
    /// The thread of the call went on, and the run did not see the return.
    Missed,
    /// A thread with the same r13 went on. It can be a new one.
    Unclear,
}

impl End {
    fn text(self) -> &'static str {
        match self {
            Self::NotSeen => "no return seen",
            Self::Missed => "return missed",
            Self::Unclear => "return unclear",
        }
    }
}

/// What one entry of the kernel into a program is.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Entry {
    /// The return of `call`, whose stack is in the segment `vsid`.
    Return { call: OpenCall, vsid: u64 },
    /// The return of one of these calls.
    Ambiguous(Vec<OpenCall>),
    /// No return of an open call: a thread started, or an interrupt ended.
    NoCall,
    /// No SLB entry holds the segment of r1.
    UnknownSpace,
}

/// The system calls that have no known return, in the order of the calls.
#[derive(Debug, Default)]
struct OpenCalls(Vec<OpenCall>);

impl OpenCalls {
    /// Adds `call`, and takes out each earlier call of its thread, with its
    /// end.
    ///
    /// The thread makes `call`, so it is no longer in the earlier one.
    fn call(&mut self, call: OpenCall) -> Vec<(OpenCall, End)> {
        let earlier = self.0.extract_if(.., |open| {
            // `sys_ppu_thread_exit` never returns.
            open.call.number != PPU_THREAD_EXIT && open.is_of_thread(call.r13, call.vsid)
        });
        let ended = earlier
            .map(|open| {
                let end = if open.entered_since {
                    End::Unclear
                } else {
                    End::Missed
                };
                (open, end)
            })
            .collect();
        self.0.push(call);
        ended
    }

    /// Finds the call that the kernel returns from at `entry`, and takes it
    /// out. Several calls that match stay open.
    fn enter(&mut self, entry: &ProblemStateEntry) -> Entry {
        let Some(vsid) = entry.vsid else {
            return Entry::UnknownSpace;
        };
        let caller = Caller {
            return_pc: entry.pc,
            r1: entry.r1,
            vsid,
        };
        let matches = |open: &OpenCall| open.caller() == Some(caller);
        let found: Vec<OpenCall> = self.0.iter().filter(|c| matches(c)).cloned().collect();
        if let [call] = found.as_slice() {
            let call = call.clone();
            self.0.retain(|open| !matches(open));
            return Entry::Return { call, vsid };
        }
        for open in &mut self.0 {
            open.entered_since |= open.is_of_thread(entry.r13, entry.vsid);
        }
        if found.is_empty() {
            Entry::NoCall
        } else {
            Entry::Ambiguous(found)
        }
    }
}

/// Reports the return of each system call of the programs of one run, and the
/// text of each `sys_tty_write`.
pub(super) struct SystemCallLog<'a> {
    sink: &'a dyn BootSink,
    /// The version of the kernel that runs.
    firmware: &'a str,
    open: OpenCalls,
}

impl<'a> SystemCallLog<'a> {
    pub(super) fn new(sink: &'a dyn BootSink, firmware: &'a str) -> Self {
        Self {
            sink,
            firmware,
            open: OpenCalls::default(),
        }
    }

    /// Takes the committed step `step` of `unit`, which is hardware thread
    /// `thread`. `call` is the system call that ended the step, and `memory` is
    /// the storage after the step.
    pub(super) fn take_step(
        &mut self,
        thread: u8,
        unit: &PpuExecutionUnit,
        result: &ExecutionStepResult,
        call: Option<KernelSystemCall>,
        step: usize,
        memory: &GuestMemory,
    ) {
        // The interrupt of a call ends its step, so the entry came first.
        if let Some(entry) = &result.local_diagnostics.problem_state_entry {
            self.enter(thread, entry, step);
        }
        if let Some(call) = call.and_then(|c| OpenCall::of_step(c, thread, unit, result)) {
            if call.call.number == TTY_WRITE {
                self.write_text(&call, unit, memory);
            }
            self.call(call);
        }
    }

    /// Gives the sink the text of the `sys_tty_write` that `unit` just made,
    /// and warns if a part of the text is missing.
    fn write_text(&self, call: &OpenCall, unit: &PpuExecutionUnit, memory: &GuestMemory) {
        let state = unit.state();
        let Some(supervisor) = state.supervisor() else {
            return;
        };
        let arguments = [state.gpr[3], state.gpr[4], state.gpr[5]];
        let ProgramText {
            channel,
            process,
            buffer,
            length,
            bytes,
        } = program_text(self.firmware, arguments, supervisor, memory);
        if !bytes.is_empty() {
            let stream = GuestStream::Tty {
                process,
                unit: None,
                channel,
            };
            self.sink.guest_text(stream, &bytes);
        }
        if bytes.len() as u64 != u64::from(length) {
            let cut = event!(
                "program_text_cut",
                "sys_tty_write: {taken} of {length} bytes at 0x{buffer:x}, {process}",
                taken = bytes.len(),
                length,
                buffer,
                process = process.to_string()
            );
            let KernelSystemCall { pc, step, .. } = call.call;
            self.sink.warn(place(call.thread, pc, step), cut);
        }
    }

    fn call(&mut self, call: OpenCall) {
        let (thread, step) = (call.thread, call.call.step);
        let recent = self.sink.recent_calls();
        let made = call.clone();
        for (earlier, end) in self.open.call(call) {
            self.report(thread, earlier.call.pc, step, earlier.ended(end));
            let end = match end {
                End::Unclear => CallEnd::Unclear,
                End::Missed | End::NotSeen => CallEnd::Missed,
            };
            if let Some(recent) = recent {
                earlier.keep_end(recent, end, step);
            }
        }
        if let Some(recent) = recent {
            made.keep(recent);
        }
    }

    fn enter(&mut self, thread: u8, entry: &ProblemStateEntry, step: usize) {
        let value = returned_text(entry.r3);
        match self.open.enter(entry) {
            Entry::NoCall => {}
            Entry::Return { call: open, vsid } => {
                let KernelSystemCall {
                    number,
                    pc,
                    step: from,
                } = open.call;
                let returned = event!(
                    "system_call_return",
                    "system call {call} returned {value}: pc 0x{pc:x}, steps {from} to {to}, r1 0x{r1:x}, r13 0x{r13:x}, VSID 0x{vsid:x}",
                    call = SystemCall(number),
                    value,
                    pc,
                    from,
                    to = step,
                    r1 = open.r1,
                    r13 = open.r13,
                    vsid
                );
                self.report(thread, pc, step, returned);
                if let Some(recent) = self.sink.recent_calls() {
                    open.keep_end(recent, CallEnd::Returned(entry.r3), step);
                }
            }
            Entry::Ambiguous(calls) => {
                let ambiguous = event!(
                    "system_call_return_ambiguous",
                    "ambiguous return {value} to 0x{pc:x}: {count} calls match",
                    value,
                    pc = entry.pc,
                    count = calls.len()
                );
                let rows = calls.iter().map(|open| open.ended(End::NotSeen));
                self.report(thread, entry.pc, step, ambiguous.with_rows(rows));
            }
            Entry::UnknownSpace => {
                let unknown = event!(
                    "system_call_return_unknown_space",
                    "return {value} to 0x{pc:x}: r1 0x{r1:x}, address space unknown",
                    value,
                    pc = entry.pc,
                    r1 = entry.r1
                );
                self.report(thread, entry.pc, step, unknown);
            }
        }
    }

    /// Reports each call that is open when the run stops after `step` steps.
    pub(super) fn finish(&self, step: usize) {
        for open in &self.open.0 {
            self.report(open.thread, open.call.pc, step, open.ended(End::NotSeen));
        }
    }

    fn report(&self, thread: u8, pc: u64, step: usize, event: Event) {
        let at = place(thread, pc, step);
        self.sink.report(Stream::LogOnly, Level::Debug, at, event);
    }
}

/// The place of an event of the hardware thread `thread`.
fn place(thread: u8, pc: u64, step: usize) -> Place {
    Place {
        step: step as u64,
        thread: Some(Thread::Hardware(thread)),
        pc: Some(pc),
    }
}

#[cfg(test)]
#[path = "tests/system_calls_tests.rs"]
mod tests;
