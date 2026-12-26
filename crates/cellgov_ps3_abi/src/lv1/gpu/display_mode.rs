//! The video modes that set the period of a display head, and what lv1
//! writes in the driver info block at each period.
//!
//! The system manager in lv1's image keeps a table of video modes. A mode
//! gives the totals of a frame, and the dividers that make the pixel clock.
//!
//! Facts: `topic:lv1.gpu.display_modes`, `topic:lv1.gpu.display_event`.

use crate::hw::ppu::CELL_PPU_TIMEBASE_HZ;

/// The clock in Hz that the pixel clock dividers divide.
///
/// Facts: `lv1.gpu.display_modes.reference_clock`.
pub const GPU_PIXEL_CLOCK_REFERENCE_HZ: u64 = 54_000_000;

/// The dividers of a pixel clock. The clock is the reference clock times
/// both multipliers, divided by both divisors and by 2^`shift`.
///
/// Facts: `lv1.gpu.display_modes.dividers`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuPixelClock {
    /// The two multipliers.
    pub multipliers: [u8; 2],
    /// The two divisors.
    pub divisors: [u8; 2],
    /// The base-2 logarithm of the last divisor.
    pub shift: u8,
}

impl GpuPixelClock {
    /// The clock in Hz, as a numerator and a denominator.
    pub const fn hz(self) -> (u64, u64) {
        let [n1, n2] = self.multipliers;
        let [m1, m2] = self.divisors;
        (
            GPU_PIXEL_CLOCK_REFERENCE_HZ * n1 as u64 * n2 as u64,
            (m1 as u64 * m2 as u64) << self.shift,
        )
    }
}

/// The parts of a progressive video mode that set its period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GpuVideoMode {
    /// The pixels of one line, with the blanked ones.
    pub line_pixels: u32,
    /// The lines of one frame, with the blanked ones.
    pub frame_lines: u32,
    /// The pixel clock.
    pub clock: GpuPixelClock,
}

impl GpuVideoMode {
    /// The period of the mode in time base ticks, or `None` when the period
    /// is not a whole number of ticks.
    pub const fn period_time_base(self) -> Option<u64> {
        let (hz, divisor) = self.clock.hz();
        let pixels = self.line_pixels as u64 * self.frame_lines as u64;
        let ticks = pixels as u128 * divisor as u128 * CELL_PPU_TIMEBASE_HZ as u128;
        if ticks.is_multiple_of(hz as u128) {
            Some((ticks / hz as u128) as u64)
        } else {
            None
        }
    }
}

/// The mode 1920x1080 progressive at 59.94 Hz, mode 12 of the table
/// [OFW-4.93 lv1 a:0x46AB08-0x46AB3F] [OFW-4.93 lv1 a:0x46B14C-0x46B157].
pub const GPU_VIDEO_MODE_1080P: GpuVideoMode = GpuVideoMode {
    line_pixels: 0x897 + 1,
    frame_lines: 0x464 + 1,
    clock: GpuPixelClock {
        multipliers: [0x32, 0x14],
        divisors: [0x0D, 0x07],
        shift: 2,
    },
};

/// The period of the display event in time base ticks, which is
/// 1001/60000 s.
///
/// CellGov runs the display in [`GPU_VIDEO_MODE_1080P`]. The other
/// progressive television modes at 59.94 Hz have the same period.
///
/// Facts: `lv1.gpu.display_event.console_rate`.
pub const GPU_DISPLAY_PERIOD_TIME_BASE: u64 = 1_331_330;

const _: () = assert!(matches!(
    GPU_VIDEO_MODE_1080P.period_time_base(),
    Some(GPU_DISPLAY_PERIOD_TIME_BASE)
));

/// The output that the video mode drives. No event reaches the other output
/// on the console.
///
/// Facts: `lv1.gpu.display_event.console_head`.
pub const GPU_DRIVEN_OUTPUT: u32 = 1;

/// The offset of the block of head 0 in the driver info block. The block of
/// the next head is
/// [`HEAD_STRIDE`](crate::lv2::rsx::driver_info::HEAD_STRIDE) bytes later
/// [OFW-4.93 lv1 a:0x224C50-0x224C58].
pub const GPU_HEAD_BLOCK: usize = 0x10B0;

/// The offset in the block of a head of the low word of the time base at the
/// last display event [OFW-4.93 lv1 a:0x224CAC].
pub const GPU_HEAD_TIME_LOW: usize = 0x24;

/// The offset in the block of a head of the count of display events, a
/// doubleword [OFW-4.93 lv1 a:0x224CA0-0x224CB4].
pub const GPU_HEAD_EVENTS: usize = 0x38;

/// The offset in the block of a head of the field of the frame, 0 or 1. The
/// high word of the time base at the last display event follows it
/// [OFW-4.93 lv1 a:0x224CA4] [OFW-4.93 lv1 a:0x224CB0].
pub const GPU_HEAD_FIELD: usize = 0x40;

#[cfg(test)]
#[path = "tests/display_mode_tests.rs"]
mod tests;
