//! One line per retired step, for `boot run --trace`.

use cellgov_core::Runtime;

use super::{
    ascii_safe_preview, fetch_raw_at, format_hle_idx, is_hypercall, longest_readable_prefix,
    raw_word_text,
};
use crate::sink::now_in;
use crate::BootSink;
use cellgov_diag::{event, Place};
use cellgov_log::{guest_bytes, Hypercall, SystemCall};

/// Report the step `unit` just retired: its PC, the raw word there, and
/// the syscall or hypercall it dispatched.
pub(crate) fn report_trace_line(
    rt: &Runtime,
    unit: cellgov_event::UnitId,
    result: &cellgov_exec::ExecutionStepResult,
    steps: usize,
    sink: &dyn BootSink,
) {
    let mem = super::unit_memory(rt, unit);
    let at = now_in(rt, unit, result.local_diagnostics.pc);
    if let Some(pc) = result.local_diagnostics.pc {
        // Zero decodes as a valid PPC instruction; distinguish unmapped from a real zero word.
        let raw = fetch_raw_at(mem, pc)
            .map(raw_word_text)
            .unwrap_or_else(|| "<unmapped>".to_string());
        sink.trace(
            at,
            event!(
                "step",
                "[{steps:>4}] u{unit} PC=0x{pc:08x}  raw={raw}  yr={yield_reason}",
                steps,
                unit = unit.raw(),
                pc,
                raw,
                yield_reason = format!("{:?}", result.yield_reason),
            ),
        );
    }
    let Some(args) = &result.syscall_args else {
        return;
    };
    let number = args[0];
    let call = if is_hypercall(result) {
        let call = Hypercall(number);
        event!("hypercall", "       -> hypercall {call}", call)
    } else if number >= 0x10000 {
        let idx = (number - 0x10000) as u32;
        event!(
            "hle_call",
            "       -> HLE #{idx}: {import}",
            idx,
            import = format_hle_idx(idx),
        )
    } else if number == cellgov_ps3_abi::lv2::syscall::TTY_WRITE {
        return report_trace_tty(at, mem, args, sink);
    } else {
        let call = SystemCall(number);
        event!("syscall", "       -> LV2 {call}", call)
    };
    sink.trace(at, call);
}

/// Report a `sys_tty_write`: its length when its buffer reads, else the
/// readable prefix, else the refusal.
///
/// The step loop sends the text of a buffer that reads to
/// [`BootSink::guest_text`].
fn report_trace_tty(
    at: Place,
    mem: &cellgov_mem::GuestMemory,
    args: &[u64; 9],
    sink: &dyn BootSink,
) {
    let buf = args[2];
    let len = args[3];
    let full = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(buf), len)
        .and_then(|r| mem.read(r));
    let write = if full.is_some() {
        event!("tty_write", "       -> LV2 tty_write ({len} bytes)", len)
    } else if let Some((readable, bytes)) = longest_readable_prefix(mem, buf, len) {
        event!(
            "tty_write_partial",
            "       -> tty (partial {readable}/{len}): {text}",
            readable,
            len,
            text = guest_bytes(readable, &ascii_safe_preview(&bytes)),
        )
    } else {
        event!(
            "tty_write_unreadable",
            "       -> LV2 tty_write (oob, 0/{len} readable)",
            len,
        )
    };
    sink.trace(at, write);
}
