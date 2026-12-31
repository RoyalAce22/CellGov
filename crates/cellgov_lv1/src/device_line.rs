//! The route from each device register file's request line to a device
//! interrupt id.
//!
//! A device register file gives the state of the device's request line
//! from its words ([`cellgov_mem::Line`]). The memory names a file only by
//! the real address of its lowest word, and names no interrupt id. The
//! run sets this route before the first step. It is configuration, as the
//! firmware version is, and no state hash covers it.
//!
//! The audio device is a part of the GPU, and hypercall 120 binds no outlet to
//! it. Its line goes to an irq outlet of the GPU open, under the id
//! [`GPU_AUDIO_INTERRUPT`].

use std::collections::BTreeMap;

use cellgov_mem::{GuestMemory, Line};
use cellgov_ps3_abi::hw::audio_output::INTR_0;
use cellgov_ps3_abi::lv1::gpu::AUDIO_REGISTER_BASE;
use cellgov_ps3_abi::lv1::io_irq_outlet::IO_IRQ_INTERRUPT_ID_MAX;

/// The device interrupt id that CellGov gives the line of the audio device.
/// No device interrupt of lv1 has it.
pub const GPU_AUDIO_INTERRUPT: u64 = u64::MAX;

const _: () = assert!(
    GPU_AUDIO_INTERRUPT > IO_IRQ_INTERRUPT_ID_MAX,
    "hypercall 120 must bind no outlet to the id of the audio device"
);

/// The real address of the lowest register of the audio device's file.
pub const GPU_AUDIO_LINE_BASE: u64 = AUDIO_REGISTER_BASE + INTR_0;

/// The device interrupt id of each routed register file line, by the
/// real address of the file's lowest word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceLines {
    interrupts: BTreeMap<u64, u64>,
    /// The states of [`Self::with_levels`].
    levels: Vec<(u64, Line)>,
}

impl DeviceLines {
    /// Routes the line of the register file whose lowest word is at the
    /// real address `base` to the device interrupt `interrupt`. A second
    /// route of `base` replaces the first.
    pub fn route(&mut self, base: u64, interrupt: u64) {
        self.interrupts.insert(base, interrupt);
    }

    /// Whether the run routes no line.
    pub fn is_empty(&self) -> bool {
        self.interrupts.is_empty()
    }

    /// The number of register files whose lines the run routes to `interrupt`.
    pub fn files_of(&self, interrupt: u64) -> usize {
        let ids = self.interrupts.values();
        ids.filter(|&&id| id == interrupt).count()
    }

    /// A copy of these routes, in which each interrupt id of `levels` has the
    /// line state that `levels` pairs with it, whatever the register file holds.
    ///
    /// A register file can already hold the store of a step that ends after
    /// the tick of the reader. The reader then passes the state from before
    /// that store.
    pub(crate) fn with_levels(&self, levels: Vec<(u64, Line)>) -> Self {
        Self {
            interrupts: self.interrupts.clone(),
            levels,
        }
    }

    /// Each routed device interrupt id of `storage`, once, and the state of
    /// its request line.
    ///
    /// The ids are in the order of the lowest address of their first
    /// register file. A route whose base names no register file of
    /// `storage` gives nothing.
    ///
    /// Two or more register files can share one interrupt id. The state of
    /// the shared line is then one of these:
    /// - [`Line::High`] when one line is high;
    /// - [`Line::Unknown`] when no line is high and one line is unknown;
    /// - [`Line::Low`] when each line is low.
    pub fn sample(&self, storage: &GuestMemory) -> Vec<(u64, Line)> {
        let mut lines: Vec<(u64, Line)> = Vec::new();
        for (base, line) in storage.register_lines() {
            let Some(&interrupt) = self.interrupts.get(&base) else {
                continue;
            };
            match lines.iter_mut().find(|(id, _)| *id == interrupt) {
                Some((_, shared)) => *shared = share(*shared, line),
                None => lines.push((interrupt, line)),
            }
        }
        for (interrupt, line) in &mut lines {
            if let Some(&(_, level)) = self.levels.iter().find(|(id, _)| id == interrupt) {
                *line = level;
            }
        }
        lines
    }

    /// The state that [`Self::sample`] gives for the device interrupt
    /// `interrupt`, or `None` when it gives none.
    pub fn line_of(&self, interrupt: u64, storage: &GuestMemory) -> Option<Line> {
        self.sample(storage)
            .into_iter()
            .find(|&(id, _)| id == interrupt)
            .map(|(_, line)| line)
    }
}

/// The state of the request line that the lines `a` and `b` share.
fn share(a: Line, b: Line) -> Line {
    match (a, b) {
        (Line::High, _) | (_, Line::High) => Line::High,
        (Line::Unknown, _) | (_, Line::Unknown) => Line::Unknown,
        (Line::Low, Line::Low) => Line::Low,
    }
}

#[cfg(test)]
#[path = "tests/device_line_tests.rs"]
mod tests;
