//! The route from each device register file's request line to a device
//! interrupt id.
//!
//! A device register file gives the state of the device's request line
//! from its words ([`cellgov_mem::Line`]). The memory names a file only by
//! the real address of its lowest word, and names no interrupt id. The
//! run sets this route before the first step. It is configuration, as the
//! firmware version is, and no state hash covers it.

use std::collections::BTreeMap;

use cellgov_mem::{GuestMemory, Line};

/// The device interrupt id of each routed register file line, by the
/// real address of the file's lowest word.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeviceLines {
    interrupts: BTreeMap<u64, u64>,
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

    /// The device interrupt id of each routed line of `storage` and the
    /// state of that line, in the order of the file's lowest address.
    ///
    /// A route whose base names no register file of `storage` gives
    /// nothing.
    pub fn sample(&self, storage: &GuestMemory) -> Vec<(u64, Line)> {
        storage
            .register_lines()
            .into_iter()
            .filter_map(|(base, line)| Some((*self.interrupts.get(&base)?, line)))
            .collect()
    }

    /// The request line of the device interrupt `interrupt` in `storage`,
    /// or `None` when no routed register file of `storage` gives it.
    ///
    /// When two or more lines route to one interrupt id, they share it. The result
    /// is then these:
    /// - [`Line::High`] when one line is high;
    /// - [`Line::Unknown`] when no line is high and one line is unknown;
    /// - [`Line::Low`] when each line is low.
    pub fn line_of(&self, interrupt: u64, storage: &GuestMemory) -> Option<Line> {
        self.sample(storage)
            .into_iter()
            .filter(|&(id, _)| id == interrupt)
            .map(|(_, line)| line)
            .reduce(|shared, line| match (shared, line) {
                (Line::High, _) | (_, Line::High) => Line::High,
                (Line::Unknown, _) | (_, Line::Unknown) => Line::Unknown,
                (Line::Low, Line::Low) => Line::Low,
            })
    }
}

#[cfg(test)]
#[path = "tests/device_line_tests.rs"]
mod tests;
