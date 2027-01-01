//! Hypercall 232, `get_rtc`: lv1 gives the real-time clock and the time
//! base of its read.
//!
//! lv1 asks the system controller for the clock, or gives the pair that
//! it kept from its last read; see [`cellgov_ps3_abi::lv1::rtc`].
//! CellGov gives [`clock_word`] as the word of the system controller. No
//! source gives the time that the system controller takes, so CellGov
//! chose to put its reply at the tick of the call.

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::GET_RTC;
use cellgov_ps3_abi::lv1::rtc::{clock_word, get_rtc_handler, lv1_milliseconds, GET_RTC_KEPT_MS};

use super::{PartitionChange, CLOCK_READ_SOURCE};
use crate::answer::{unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GET_RTC,
    name: "get_rtc",
    cost: None,
    handler: |request, input| {
        let last = input.groups.partition().clock_read();
        get_rtc(request, last, input.firmware)
    },
}];

/// One read of the system controller's clock: the pair that lv1 keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClockRead {
    /// The clock word, which `get_rtc` returns in r4.
    pub word: u32,
    /// The time base of the read, which `get_rtc` returns in r5.
    pub time_base: u64,
}

impl ClockRead {
    /// The sync-state term of the read, on the lane source
    /// `CLOCK_READ_SOURCE`.
    pub(super) fn sync_term(&self) -> u128 {
        lanes::value_term(CLOCK_READ_SOURCE, 0, self)
    }
}

/// Fields 1 and 2: the clock word and the time base of the read.
impl LaneValue for ClockRead {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, u64::from(self.word));
        lanes.lane(2, 0, self.time_base);
    }
}

/// Hypercall 232: the answer is 0 in r3, the clock word in r4 and the time
/// base of its read in r5, with r6 to r10 cleared.
///
/// The answer gives the pair of `last` while lv1's millisecond clock is at
/// most [`GET_RTC_KEPT_MS`] past that read. A `last` of `None` stands for
/// the image's kept pair and time, which are zero. Any other call reads
/// the system controller, and the answer carries the new pair.
///
/// The read and the millisecond clock use
/// [`HypercallRequest::read_time_base`], or the time base of `last` when
/// that is later.
///
/// The call is a refusal when no lv1 image read shows the handler for
/// `firmware`.
pub(crate) fn get_rtc(
    request: &HypercallRequest,
    last: Option<ClockRead>,
    firmware: Option<&str>,
) -> HypercallDisposition {
    if firmware.and_then(get_rtc_handler).is_none() {
        return HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
            number: request.number,
            unit: request.unit,
            pc: request.pc,
            what: unmodelled("a get_rtc at a firmware whose lv1 handler is not read"),
        });
    }
    let kept = last.unwrap_or(ClockRead {
        word: 0,
        time_base: 0,
    });
    // [CBE-Handbook p:376 s:13.2.2] A value read from the TB register is never below an earlier read, except at the wrap from 2^64 - 1 to 0.
    // Each unit has its own clock, so a call can come from a clock behind `last`.
    let time_base = request.read_time_base().max(kept.time_base);
    // lv1 compares the difference as an unsigned value
    // [OFW-4.93 lv1 a:0x2F767C-0x2F7684].
    let elapsed = lv1_milliseconds(time_base).wrapping_sub(lv1_milliseconds(kept.time_base));
    if elapsed <= GET_RTC_KEPT_MS {
        return HypercallDisposition::Answered(pair(kept));
    }
    let read = ClockRead {
        word: clock_word(time_base),
        time_base,
    };
    let mut answer = pair(read);
    answer.push_change(PartitionChange::ClockRead(read));
    HypercallDisposition::Answered(answer)
}

fn pair(read: ClockRead) -> HypercallAnswer {
    HypercallAnswer::success([u64::from(read.word), read.time_base])
}

#[cfg(test)]
#[path = "tests/rtc_tests.rs"]
mod tests;
