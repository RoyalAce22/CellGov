//! The real-time clock call of lv1:
//! - the handler of `get_rtc` (hypercall 232);
//! - the paths that the handler takes;
//! - the two lv1 globals on the reference console that select the path.
//!
//! The facts come from the 4.93 `lv1.self`, decrypted offline and read
//! with `cellgov dev disasm`. The repository holds no byte of lv1, only
//! these facts.
//!
//! # The handler
//!
//! The handler [OFW-4.93 lv1 a:0x2F75B8] takes these steps:
//! 1. It tests the protocol version global of [`GetRtcHandler`]. A
//!    version other than 1 returns 0 in r3, r4 and r5
//!    [OFW-4.93 lv1 a:0x2F7648-0x2F765C] [OFW-4.93 lv1 a:0x2F7934-0x2F7948].
//!    The image holds -1 in the global [OFW-4.93 lv1 a:0x35B448-0x35B44F].
//!    At -1 the test first puts the value of lv1's setting
//!    `sys.syscon.protocol_version` in the global, or 0 when the lookup
//!    fails, and then tests that value
//!    [OFW-4.93 lv1 a:0x20A120-0x20A188] [OFW-4.93 lv1 a:0x31DF28].
//! 2. It subtracts the millisecond clock of its last read of the system
//!    controller from the millisecond clock now, [`lv1_milliseconds`]
//!    [OFW-4.93 lv1 a:0x2F7670-0x2F7684].
//! 3. A difference of at most [`GET_RTC_KEPT_MS`] returns 0 in r3 and
//!    the kept pair in r4 and r5 [OFW-4.93 lv1 a:0x2F7824-0x2F7848].
//! 4. A larger difference sends a request to the system controller and
//!    waits for the reply [OFW-4.93 lv1 a:0x2F7688-0x2F77AC]. When the
//!    reply arrives, the handler reads the time base
//!    [OFW-4.93 lv1 a:0x2F77B0-0x2F77B8]. A good reply gives the clock
//!    word. The handler keeps the clock word and the time base, and
//!    returns them in r4 and r5 [OFW-4.93 lv1 a:0x2F7918-0x2F7944].
//!    It stores the millisecond clock of the read when the send returns,
//!    before it checks the request or the reply
//!    [OFW-4.93 lv1 a:0x2F7764-0x2F7770]. So after a sent request that
//!    fails, a call within [`GET_RTC_KEPT_MS`] takes step 3 and returns 0
//!    and the old kept pair.
//!
//! The kept pair and the millisecond clock of the last read are zero in
//! the image [OFW-4.93 lv1 a:0x373E28-0x373E3F]. Only this handler
//! writes them: the TOC slots that locate them have no other reader
//! [OFW-4.93 lv1 a:0x358AA8-0x358ABF].
//!
//! The system controller read fails in these ways. The handler then
//! writes no return slot, and the vector's entry zeroes the slots
//! [OFW-4.93 lv1 a:0x0C08], so r4 and r5 return 0:
//! - A read that is in progress on another thread returns
//!   [`LV1_BUSY`](super::status::LV1_BUSY)
//!   [OFW-4.93 lv1 a:0x2F76B0-0x2F76BC] [OFW-4.93 lv1 a:0x2F7968-0x2F7984].
//! - A request or a reply that fails lv1's checks returns
//!   [`LV1_INTERNAL_ERROR`](super::status::LV1_INTERNAL_ERROR)
//!   [OFW-4.93 lv1 a:0x2F780C-0x2F7820].
//! - A reply whose status byte is not 0 returns
//!   [`LV1_HARDWARE_ERROR`](super::status::LV1_HARDWARE_ERROR)
//!   [OFW-4.93 lv1 a:0x2F78F8-0x2F7914].
//!
//! Each status is zero-extended to 64 bits.
//!
//! # The clock word
//!
//! The clock word counts seconds, from about 2000-01-01 00:00:00 UTC.
//! Linux gives both facts:
//! - `read_rtc` in `arch/powerpc/platforms/ps3/time.c` returns the word
//!   of `lv1_get_rtc`, and `ps3_get_boot_time` adds the os area's
//!   `rtc_diff` to it.
//! - `struct os_area_params` in `arch/powerpc/platforms/ps3/os-area.c`
//!   gives `rtc_diff` as the seconds between 1970 and the word. Its
//!   comment says that the word is read-only and approximates seconds
//!   since 2000-01-01 00:00:00 UTC.
//!
//! No source gives the word at time base 0. Linux's rtc driver does not
//! change the word: `drivers/rtc/rtc-ps3.c`, `ps3_set_time`, keeps the
//! set time less the word as `rtc_diff`. No source shows what GameOS's
//! set path does to it.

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
/// The image holds 0 in the global [OFW-4.93 lv1 a:0x372148-0x37214F].
/// The millisecond clock's first call
/// stores lv1's `be.0.tb_clk` setting divided by 100000 there
/// [OFW-4.93 lv1 a:0x2B9BD0-0x2B9C20] [OFW-4.93 lv1 a:0x31DE78].
/// [`RTC_STATE_CAPTURE`] reads this value.
pub const LV1_TIME_BASE_CLOCK: u64 = CELL_PPU_TIMEBASE_HZ / 100_000;

/// The handler's millisecond clock at the time base `time_base`: the
/// time base divided by 100 times [`LV1_TIME_BASE_CLOCK`]. The divide is
/// signed, so lv1 sees a time base of 2^63 or more as negative
/// [OFW-4.93 lv1 a:0x2B9C30-0x2B9C34].
pub const fn lv1_milliseconds(time_base: u64) -> u64 {
    let divisor = (LV1_TIME_BASE_CLOCK * 100).cast_signed();
    (time_base.cast_signed() / divisor).cast_unsigned()
}

#[cfg(test)]
#[path = "tests/rtc_tests.rs"]
mod tests;
