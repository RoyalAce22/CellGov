//! The text of a guest's call and of its values.

use cellgov_diag::{CallNumber, Thread};
use cellgov_ps3_abi::lv2::syscall::{
    PPU_THREAD_EXIT, PROCESS_EXIT, PROCESS_EXIT2, UNRESOLVED_IMPORT,
};

use crate::names::{CellError, Hypercall, SystemCall};

/// The name of the system that gets the call, as its lines start.
pub fn call_source(number: CallNumber) -> &'static str {
    match number {
        CallNumber::System(_) => "lv2",
        CallNumber::Hypercall(_) => "lv1",
    }
}

/// Whether the call ends its thread, so that no return follows it.
pub fn is_exit(number: CallNumber) -> bool {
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
pub fn call_name(number: CallNumber) -> String {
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

/// The sentence that `details` continues when it is about `call`:
/// `sys_process_exit (22) has no dispatch handler`. With no call, it is
/// `details` alone.
pub fn about_call(call: Option<CallNumber>, details: &str) -> String {
    match call {
        Some(number) => format!("{} {details}", call_name(number)),
        None => details.to_owned(),
    }
}

/// The r3 of a return. Only a system call returns an LV2 error code.
pub fn result_text(number: CallNumber, r3: u64) -> String {
    match (number, CellError::of_r3(r3)) {
        (CallNumber::System(_), Some(code)) => code.to_string(),
        _ => format!("0x{r3:x}"),
    }
}

/// The arguments of a call, r3 to r10.
pub fn args_text(args: &[u64; 8]) -> String {
    args.map(|arg| format!("0x{arg:x}")).join(" ")
}

/// The address of an instruction, or `unknown`.
pub fn pc_text(pc: Option<u64>) -> String {
    pc.map_or_else(|| "unknown".to_owned(), |pc| format!("0x{pc:x}"))
}

/// The name of a thread: `unit 3`, or `thread 0` for a hardware thread.
pub fn thread_text(thread: Thread) -> String {
    match thread {
        Thread::Unit(unit) => format!("unit {}", unit.raw()),
        Thread::Hardware(thread) => format!("thread {thread}"),
    }
}
