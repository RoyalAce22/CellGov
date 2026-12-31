//! The reply words that lv1's services write.
//!
//! lv1's live 4.93 table sends some hypercall numbers to a service
//! through one thunk. The service writes its results to reply words, and
//! the thunk copies seven of these words to r4 to r10. A word that the
//! service does not write holds what earlier hypercalls of the hardware
//! thread left on lv1's stack. That word has no fixed value, so the
//! register is unsourced. CellGov gives 0 in it. The 4.93 kernel computes
//! nothing from an unsourced register at any call site of a number in
//! [`SERVICE_REPLIES`].
//!
//! Facts: `topic:lv1.dispatch.service_reply`.

use super::call;
use super::status::{zero_extended, LV1_SUCCESS};
use super::table::runs_service;

/// How many output registers a service of the live 4.93 table writes.
///
/// The service writes the registers from r4 up, with no gap.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceReply {
    /// The hypercall number.
    pub number: u64,
    /// The count for a call that returns `LV1_SUCCESS`.
    pub success: u8,
    /// The count for a call that returns another status.
    pub failure: u8,
}

const fn reply(number: u64, success: u8, failure: u8) -> ServiceReply {
    ServiceReply {
        number,
        success,
        failure,
    }
}

/// The reply of the service of each number that CellGov answers, ascending
/// by number.
///
/// The rows of the console calls (105 to 107, 109 and 231) hold with the
/// console gate off, where each call returns `LV1_SUCCESS`; see
/// [`super::console`].
///
/// A new row needs a fact for each call site of its number in the 4.93
/// kernel. The fact says which of r4 to r10 the kernel reads after the call.
///
/// Facts: `topic:lv1.dispatch.service_reply`.
pub const SERVICE_REPLIES: &[ServiceReply] = &[
    reply(call::ALLOCATE_MEMORY, 2, 0),
    reply(call::PUT_IOPTE, 0, 0),
    reply(call::READ_REPOSITORY_NODE, 2, 2),
    reply(call::LOGICAL_CONSOLE_CONSTRUCT, 0, 0),
    reply(call::LOGICAL_CONSOLE_DESTRUCT, 0, 0),
    reply(call::LOGICAL_CONSOLE_SEND, 1, 1),
    reply(call::LOGICAL_CONSOLE_FLUSH, 0, 0),
    reply(call::ALLOCATE_IO_SEGMENT, 1, 0),
    reply(call::RELEASE_IO_SEGMENT, 0, 0),
    reply(call::MAP_HTAB, 1, 0),
    reply(call::LOGICAL_CONSOLE_TRY_FLUSH, 0, 0),
];

/// Which of r4 to r10 have a source after a hypercall returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputSource {
    /// Each register has a source. lv1's return gives 0 to each register
    /// that a direct handler does not write.
    ///
    /// This holds for the calls that CellGov answers. CellGov refuses a failed
    /// call whose direct handler copies stack data to a register.
    ///
    /// Facts: `topic:lv1.dispatch.sc_vector`,
    /// `lv1.spe.get_spe_interrupt_status_handler_reply`.
    Every,
    /// This many registers from r4 up have a source. lv1 leaves data from
    /// its stack in the others.
    Service(u8),
    /// [`output_source`] gives this in these cases:
    /// - no capture gives the firmware's table;
    /// - the number is past the end of the table;
    /// - [`SERVICE_REPLIES`] has no row for the number's service.
    Unknown,
}

/// Which of r4 to r10 have a source after hypercall `number` returns `r3`
/// at the firmware version `firmware`.
///
/// The caller is in problem state when `problem_state` is set.
pub fn output_source(firmware: &str, number: u64, problem_state: bool, r3: u64) -> OutputSource {
    match runs_service(firmware, number, problem_state) {
        None => OutputSource::Unknown,
        Some(false) => OutputSource::Every,
        Some(true) => match SERVICE_REPLIES.iter().find(|row| row.number == number) {
            None => OutputSource::Unknown,
            Some(row) if r3 == zero_extended(LV1_SUCCESS) => OutputSource::Service(row.success),
            Some(row) => OutputSource::Service(row.failure),
        },
    }
}

#[cfg(test)]
#[path = "tests/service_reply_tests.rs"]
mod tests;
