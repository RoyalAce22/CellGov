//! Hypercall 44, `shutdown_logical_partition`: the end of the caller's
//! partition.
//!
//! lv1's handler [OFW-4.93 lv1 a:0x2EBF5C-0x2EC080] passes the command in
//! r3 to the partition's state change [OFW-4.93 lv1 a:0x2CBCBC-0x2CBF68].
//! That routine does these steps for a running partition, state 0:
//! 1. It keeps the command, and does not check it.
//! 2. It moves the partition to an ending state.
//! 3. It tells each listener of the partition.
//!
//! The handler then returns `LV1_SUCCESS`. A partition in a later state
//! gets `LV1_WRONG_STATE` or `LV1_SUCCESS`, and its state does not
//! change. The partition that CellGov runs is in state 0 at every call,
//! because the first call ends the run.

use cellgov_ps3_abi::lv1::call::SHUTDOWN_LOGICAL_PARTITION;

use crate::answer::{HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: SHUTDOWN_LOGICAL_PARTITION,
    name: "shutdown_logical_partition",
    cost: None,
    handler: |request, _| shutdown(request),
}];

/// The end of the run at `request`, with the command from r3.
///
/// The partition ends after lv1's return, at a time that CellGov does not
/// model, so the caller gets no return.
fn shutdown(request: &HypercallRequest) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::PartitionShutdown {
        unit: request.unit,
        pc: request.pc,
        command: request.inputs[0],
    })
}

#[cfg(test)]
#[path = "tests/shutdown_tests.rs"]
mod tests;
