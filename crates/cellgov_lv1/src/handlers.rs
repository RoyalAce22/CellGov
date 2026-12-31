//! The dispatch of a hypercall to the handler that each group registers
//! for its number.

use cellgov_mem::GuestMemory;

use super::answer::HypercallDisposition;
use super::device_line::DeviceLines;
use super::group::hypercall::HandlerInput;
use super::group::state::GroupStates;
use super::group::table;
use super::identity::SYNTHETIC_CONSOLE_IDENTITY;
use super::request::{CallerTranslation, HypercallRequest};
use super::vector;

/// The numbers a handler answers, ascending. Every other number takes
/// the null backend, unless lv1's vector answers it first.
pub fn answered_numbers() -> Vec<u64> {
    let mut numbers: Vec<u64> = table::registrations().map(|h| h.number).collect();
    numbers.sort_unstable();
    numbers
}

/// Whether a handler answers hypercall `number`.
pub fn answers(number: u64) -> bool {
    table::registration(number).is_some()
}

/// The disposition of `request` from a hypervisor that answers for the
/// firmware version `firmware` and holds the group states `groups`.
///
/// `storage` is the caller's real address space. The page table calls
/// read the page table there, and the bitmap and plug calls write the
/// bitmaps there. `caller` tells whether the caller takes the page table
/// load of an address space selection.
///
/// The first of these that applies answers the call:
/// 1. lv1's vector, for a number past the table or a problem-state call;
/// 2. the handler that a group registers for the number;
/// 3. the null backend.
///
/// This function routes no device register file line to an interrupt id,
/// it gives no registers of the caller, and it serves
/// [`SYNTHETIC_CONSOLE_IDENTITY`].
pub fn answer(
    request: &HypercallRequest,
    caller: CallerTranslation,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let input = HandlerInput {
        firmware,
        groups,
        storage,
        caller,
        registers: None,
        lines: &DeviceLines::default(),
        identity: &SYNTHETIC_CONSOLE_IDENTITY,
        from_gpu: false,
    };
    dispatch(request, &input)
}

/// The disposition of `request`, as [`answer`] gives it, from `input`.
pub(crate) fn dispatch(
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> HypercallDisposition {
    if let Some(disposition) = vector::vector_disposition(request, input.firmware) {
        return disposition;
    }
    match table::registration(request.number) {
        Some(hypercall) => (hypercall.handler)(request, input),
        None => vector::null_backend(request, input.firmware),
    }
}

#[cfg(test)]
#[path = "tests/handler_tests.rs"]
mod tests;
