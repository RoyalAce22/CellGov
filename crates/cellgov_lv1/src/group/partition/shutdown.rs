//! Hypercall 44, `shutdown_logical_partition`: the end of the caller's
//! partition.
//!
//! For a running partition, state 0, lv1 keeps the command from r3
//! without a check, starts the end of the partition, and returns
//! `LV1_SUCCESS`. A partition in a later state gets `LV1_WRONG_STATE` or
//! `LV1_SUCCESS`, and its state does not change. The partition that
//! CellGov runs is in state 0 at every call, because the first call ends
//! the run.
//!
//! Facts: `docs/reference/facts/lv1/partition.md`, section `shutdown_logical_partition`.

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
