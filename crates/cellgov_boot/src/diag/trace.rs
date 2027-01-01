//! One line per retired step, for `boot run --trace`.

use cellgov_core::Runtime;

use super::{
    ascii_safe_preview, fetch_raw_at, format_hle_idx, is_hypercall, longest_readable_prefix,
    raw_word_text,
};
use crate::BootSink;
use cellgov_log::guest_bytes;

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
    if let Some(pc) = result.local_diagnostics.pc {
        // Zero decodes as a valid PPC instruction; distinguish unmapped from a real zero word.
        let raw = fetch_raw_at(mem, pc)
            .map(raw_word_text)
            .unwrap_or_else(|| "<unmapped>".to_string());
        sink.trace(&format!(
            "[{steps:>4}] u{} PC=0x{pc:08x}  raw={raw}  yr={:?}",
            unit.raw(),
            result.yield_reason
        ));
    }
    let Some(args) = &result.syscall_args else {
        return;
    };
    if is_hypercall(result) {
        sink.trace(&format!("       -> hypercall {}", args[0]));
    } else if args[0] >= 0x10000 {
        let idx = (args[0] - 0x10000) as u32;
        sink.trace(&format!("       -> HLE #{idx}: {}", format_hle_idx(idx)));
    } else if args[0] == cellgov_ps3_abi::lv2::syscall::TTY_WRITE {
        report_trace_tty(mem, args, sink);
    } else {
        sink.trace(&format!("       -> LV2 syscall {}", args[0]));
    }
}

/// Report a `sys_tty_write`: its length when its buffer reads, else the
/// readable prefix, else the refusal.
///
/// The step loop sends the text of a buffer that reads to
/// [`BootSink::guest_text`].
fn report_trace_tty(mem: &cellgov_mem::GuestMemory, args: &[u64; 9], sink: &dyn BootSink) {
    let buf = args[2];
    let len = args[3];
    let full = cellgov_mem::ByteRange::new(cellgov_mem::GuestAddr::new(buf), len)
        .and_then(|r| mem.read(r));
    if full.is_some() {
        sink.trace(&format!("       -> LV2 tty_write ({len} bytes)"));
        return;
    }
    match longest_readable_prefix(mem, buf, len) {
        Some((n, bytes)) => {
            let text = guest_bytes(n, &ascii_safe_preview(&bytes));
            sink.trace(&format!("       -> tty (partial {n}/{len}): {text}"));
        }
        None => sink.trace(&format!("       -> LV2 tty_write (oob, 0/{len} readable)")),
    }
}
