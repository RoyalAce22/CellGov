//! The real-time clock call of lv1:
//! - the handler of `get_rtc` (hypercall 232);
//! - the paths that the handler takes;
//! - the two lv1 globals on the reference console that select the path.
//!
//! The handler takes one of these paths:
//! - A protocol version other than [`GET_RTC_PROTOCOL_VERSION`] returns
//!   0 in r3, r4 and r5.
//! - A call at most [`GET_RTC_KEPT_MS`] after the last system controller
//!   read returns 0 in r3 and the kept pair in r4 and r5.
//! - Any other call reads the system controller. It returns 0 in r3, the
//!   clock word in r4 and the time base of the read in r5, and keeps the
//!   pair.
//!
//! The handler stores the time of a read before it checks the request or
//! the reply. After a sent request that fails, a call within
//! [`GET_RTC_KEPT_MS`] returns 0 and the old kept pair. The kept pair and
//! the time of the last read are zero in the image, and only this handler
//! writes them.
//!
//! A system controller read that fails returns one of these statuses,
//! zero-extended, with 0 in r4 and r5:
//! - [`LV1_BUSY`](super::status::LV1_BUSY);
//! - [`LV1_INTERNAL_ERROR`](super::status::LV1_INTERNAL_ERROR);
//! - [`LV1_HARDWARE_ERROR`](super::status::LV1_HARDWARE_ERROR).
//!
//! The clock word counts seconds, from about 2000-01-01 00:00:00 UTC. No
//! source shows what the set path of GameOS does to it. CellGov chooses
//! the word at time base 0 ([`CLOCK_WORD_ORIGIN`]).
//!
//! Facts: `hcall:get_rtc`, `topic:lv1.partition.system_controller_read`,
//! `topic:lv1.partition.clock_word`.

use crate::hw::ppu::CELL_PPU_TIMEBASE_HZ;

/// The hypercall 232 handler in one firmware's lv1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GetRtcHandler {
    /// The firmware version, such as `"4.93"`.
    pub firmware: &'static str,
    /// The address of the `get_rtc` handler.
    pub handler: u32,
    /// The address of the doubleword that holds lv1's system controller
    /// protocol version.
    pub protocol_version: u32,
    /// The address of the doubleword that holds the time-base clock in
    /// units of 100 kHz.
    pub time_base_clock: u32,
}

/// Each firmware whose lv1 image shows the handler, ascending.
///
/// The address is the entry of hypercall 232 in the live 4.93 hypercall
/// table ([`super::table::LIVE_TABLE_HANDLERS`]). The capture
/// [`RTC_STATE_CAPTURE`] reads both globals at each firmware listed here.
pub const GET_RTC_HANDLERS: &[GetRtcHandler] = &[GetRtcHandler {
    firmware: "4.93",
    handler: 0x2F75B8,
    protocol_version: 0x35B448,
    time_base_clock: 0x372148,
}];

/// The handler of the firmware version `firmware`, or `None` when no lv1
/// image read shows it.
pub fn get_rtc_handler(firmware: &str) -> Option<&'static GetRtcHandler> {
    GET_RTC_HANDLERS
        .iter()
        .find(|handler| handler.firmware == firmware)
}

/// The protocol version at which the handler reads the clock.
///
/// The routine that the handler calls returns true only for this
/// version [OFW-4.93 lv1 a:0x20A0F4-0x20A11C]
/// [OFW-4.93 lv1 a:0x20A164-0x20A17C].
pub const GET_RTC_PROTOCOL_VERSION: u64 = 1;

/// The most milliseconds after the last system controller read for
/// which the handler returns the kept pair
/// [OFW-4.93 lv1 a:0x2F7680-0x2F7684].
pub const GET_RTC_KEPT_MS: u64 = 99;

/// The console capture of the two globals of [`GetRtcHandler`] on the
/// reference console.
///
/// The value is the capture's ID in the microtest suite. Its README gives
/// the method.
pub const RTC_STATE_CAPTURE: &str = "lv1_rtc_state";

/// The time-base clock global's value: the time-base frequency in units
/// of 100 kHz.
///
/// [`RTC_STATE_CAPTURE`] reads this value.
///
/// Facts: `topic:lv1.partition.time_base_clock_global`.
pub const LV1_TIME_BASE_CLOCK: u64 = CELL_PPU_TIMEBASE_HZ / 100_000;

/// The handler's millisecond clock at the time base `time_base`: the
/// time base divided by 100 times [`LV1_TIME_BASE_CLOCK`]. The divide is
/// signed, so lv1 sees a time base of 2^63 or more as negative
/// [OFW-4.93 lv1 a:0x2B9C30-0x2B9C34].
pub const fn lv1_milliseconds(time_base: u64) -> u64 {
    let divisor = (LV1_TIME_BASE_CLOCK * 100).cast_signed();
    (time_base.cast_signed() / divisor).cast_unsigned()
}

/// The clock word at time base 0: CellGov's choice.
///
/// The word of a console is that console's own clock, so no source gives
/// one value. No host clock reaches the guest through the word.
pub const CLOCK_WORD_ORIGIN: u32 = 0;

/// The clock word that a read at the time base `time_base` gives:
/// [`CLOCK_WORD_ORIGIN`] plus the whole seconds of `time_base`.
///
/// lv1 loads 32 bits of the reply as the word
/// [OFW-4.93 lv1 a:0x2F7924-0x2F792C], so the count wraps after 2^32
/// seconds.
///
/// Facts: `topic:lv1.partition.clock_word`.
pub const fn clock_word(time_base: u64) -> u32 {
    CLOCK_WORD_ORIGIN.wrapping_add((time_base / CELL_PPU_TIMEBASE_HZ) as u32)
}

#[cfg(test)]
#[path = "tests/rtc_tests.rs"]
mod tests;
