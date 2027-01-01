//! The words of a gap and of a stop.

use cellgov_diag::{Gap, GapKind, System};

/// The name of `system` at the start of a line.
fn name_of(system: System) -> &'static str {
    match system {
        System::Boot => "boot",
        System::Gpu => "gpu",
        System::Lv1 => "lv1",
        System::Lv2 => "lv2",
        System::Memory => "memory",
        System::Mmio => "mmio",
        System::ModuleStart => "module_start",
        System::Ppu => "ppu",
        System::Spu => "spu",
        System::Storage => "storage",
    }
}

/// The text of `gap` inside a sentence:
/// `<label>: <thing>, when <case> (needs: <part>)`. The label is `not modelled`
/// or `not provided`.
pub fn gap_text(gap: &Gap) -> String {
    let label = match gap.kind {
        GapKind::NotModelled => "not modelled",
        GapKind::NotProvided => "not provided",
    };
    let mut text = format!("{label}: {}", gap.thing);
    if let Some(when) = gap.when {
        text.push_str(", when ");
        text.push_str(when);
    }
    if let Some(needs) = gap.needs {
        text.push_str(" (needs: ");
        text.push_str(needs);
        text.push(')');
    }
    text
}

/// The line of a run that goes on without the part of `gap`.
pub fn gap_line(gap: &Gap) -> String {
    // Each label starts with an ASCII letter.
    let mut text = gap_text(gap);
    text[..1].make_ascii_uppercase();
    format!("{}: {text}", name_of(gap.system))
}

/// Why a run stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopReason {
    /// The run needs a part that it does not have.
    Gap(Gap),
    /// Another event of the system, in words.
    Event(System, String),
}

impl StopReason {
    /// The name of the system, as each line about the stop starts.
    pub fn source(&self) -> &'static str {
        name_of(match self {
            Self::Gap(gap) => gap.system,
            Self::Event(system, _) => *system,
        })
    }
}

/// The line of the stop of a run: `<system>: Stopped: <reason>`.
pub fn stop_line(reason: &StopReason) -> String {
    let source = reason.source();
    match reason {
        StopReason::Gap(gap) => format!("{source}: Stopped: {}", gap_text(gap)),
        StopReason::Event(_, text) => format!("{source}: Stopped: {text}"),
    }
}

#[cfg(test)]
#[path = "tests/gap_tests.rs"]
mod tests;
