//! Priority classes for [`crate::OrderingKey`].

/// Priority of a runtime event.
///
/// Lower numeric values have higher priority, following the PPE interrupt controller's convention.
///
/// Variant order and numeric values define the priority tie-break in [`crate::OrderingKey`].
/// Facts: `hw.ppu.interrupt_priority.numeric_order`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, strum::VariantArray,
)]
#[repr(u8)]
pub enum PriorityClass {
    /// Runtime-essential events take priority at the same guest time.
    Critical = 0,
    /// Latency-sensitive events.
    High = 1,
    /// The default class.
    #[default]
    Normal = 2,
    /// Best-effort events.
    Background = 3,
}

#[cfg(test)]
#[path = "tests/priority_tests.rs"]
mod tests;
