//! Hypercall 232, `get_rtc`: lv1 gives the real-time clock and the time
//! base of its read.
//!
//! lv1 asks the system controller for the clock, or gives the pair that
//! it kept from its last read; see [`cellgov_ps3_abi::lv1::rtc`].
//! CellGov models no system controller clock, so the hypervisor keeps no
//! pair. The pair and the time of the last read stay at the zeroes of
//! lv1's image.

use cellgov_ps3_abi::hw::ppu::PPU_TIME_BASE_ORIGIN;
use cellgov_ps3_abi::lv1::call::GET_RTC;
use cellgov_ps3_abi::lv1::rtc::{get_rtc_handler, lv1_milliseconds, GET_RTC_KEPT_MS};

use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GET_RTC,
    name: "get_rtc",
    cost: None,
    handler: |request, input| get_rtc(request, input.firmware),
}];

/// Hypercall 232: the answer is 0 in r3 to r10 while lv1's millisecond
/// clock is at most [`GET_RTC_KEPT_MS`]. lv1 then gives its kept pair,
/// which is zero.
///
/// The millisecond clock reads the time base of the call's guest tick.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - the millisecond clock is past [`GET_RTC_KEPT_MS`], so lv1 reads the
///   system controller's clock.
pub(crate) fn get_rtc(request: &HypercallRequest, firmware: Option<&str>) -> HypercallDisposition {
    if firmware.and_then(get_rtc_handler).is_none() {
        return refuse(
            request,
            "a get_rtc at a firmware whose lv1 handler is not read",
        );
    }
    let time_base =
        PPU_TIME_BASE_ORIGIN.wrapping_add(cellgov_time::ticks_to_tb(request.tick.raw()));
    if lv1_milliseconds(time_base) > GET_RTC_KEPT_MS {
        return refuse(
            request,
            "a get_rtc that reads the system controller's clock, which CellGov does not model",
        );
    }
    HypercallDisposition::Answered(HypercallAnswer::success([]))
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

#[cfg(test)]
#[path = "tests/rtc_tests.rs"]
mod tests;
