//! The CLI's rendering of a boot's narration.

use std::rc::Rc;

use cellgov_boot::BootSink;

/// Writes a boot's narration to the console.
///
/// The guest channel flushes, so a fault stack on stderr cannot
/// interleave with the output that preceded it.
struct ConsoleSink;

impl BootSink for ConsoleSink {
    fn note(&self, line: &str) {
        println!("{line}");
    }

    fn warn(&self, line: &str) {
        eprintln!("{line}");
    }

    fn guest_text(&self, text: &str) {
        use std::io::Write;
        print!("{text}");
        let _ = std::io::stdout().flush();
    }
}

/// Warn with the first LV2 host invariant break of the boot.
///
/// The host records each break and prints nothing, so this line is the
/// only detail a run or a bench measurement gives of a break. The line
/// carries no `BENCH_` prefix, so the bench witness reader skips it.
pub(crate) fn warn_first_invariant_break(rt: &cellgov_core::Runtime, sink: &dyn BootSink) {
    if let Some(line) = rt.lv2_host().observability().first_invariant_break_line() {
        sink.warn(&line);
    }
}

/// The sink both boot commands write their narration to.
pub(crate) fn console_sink() -> Rc<dyn BootSink> {
    Rc::new(ConsoleSink)
}
