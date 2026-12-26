//! The operation of `gpu_context_attribute` that sets what gives the display
//! events of a head, and how often.
//!
//! For each output, the GPU has one unit for the display event and one for
//! the second display event. The video mode or a clock drives each unit.
//!
//! Facts: `topic:lv1.gpu.display_frequency`.

use super::{GPU_DISPLAY_PERIOD_TIME_BASE, GPU_PIXEL_CLOCK_REFERENCE_HZ};
use crate::hw::ppu::CELL_PPU_TIMEBASE_HZ;

/// The operation of `gpu_context_attribute` that sets the frequency of the
/// display events of a head. The low words of the registers hold these
/// values:
/// - r5: the head;
/// - r6: the frequency, from [`GPU_FREQUENCY_VIDEO_MODE`] to
///   [`GPU_FREQUENCY_OFF`];
/// - r7: 1 for the display event or 2 for the second display event.
///
/// Facts: `lv1.gpu.display_frequency.arguments`.
pub const GPU_ATTRIBUTE_DISPLAY_FREQUENCY: u32 = 0x108;

/// The least frequency number. The events come at the vertical blanks of the
/// video mode of the head's output. The next number,
/// [`GPU_FREQUENCY_AT_OPEN`], does the same.
///
/// Facts: `lv1.gpu.display_frequency.video_mode`.
pub const GPU_FREQUENCY_VIDEO_MODE: u32 = 1;

/// The frequency number of each head after a GPU open
/// [OFW-4.93 lv1 a:0x223FEC-0x223FF8].
pub const GPU_FREQUENCY_AT_OPEN: u32 = 2;

/// The frequency number for which the events come from a clock, whatever the
/// video mode is. lv1 turns the unit off and on again in the call, so CellGov
/// starts the count at the call.
///
/// Facts: `lv1.gpu.display_frequency.clock`.
pub const GPU_FREQUENCY_CLOCK: u32 = 3;

/// The frequency number that turns the events off
/// [OFW-4.93 lv1 a:0x223A14-0x223A44].
pub const GPU_FREQUENCY_OFF: u32 = 4;

/// The count that lv1 stores for [`GPU_FREQUENCY_CLOCK`], in ticks of the
/// clock from one event to the next.
///
/// No read shows the rate of this clock. At [`GPU_PIXEL_CLOCK_REFERENCE_HZ`],
/// the count is exactly the period of the video modes at 59.94 Hz. So CellGov
/// takes that rate.
///
/// Facts: `lv1.gpu.display_frequency.clock`,
/// `lv1.gpu.display_frequency.clock_rate`.
pub const GPU_FREQUENCY_CLOCK_COUNT: u64 = 900_900;

// At that rate, the period of the clock is the period of the video mode.
const _: () = assert!(
    GPU_FREQUENCY_CLOCK_COUNT * CELL_PPU_TIMEBASE_HZ
        == GPU_DISPLAY_PERIOD_TIME_BASE * GPU_PIXEL_CLOCK_REFERENCE_HZ
);
