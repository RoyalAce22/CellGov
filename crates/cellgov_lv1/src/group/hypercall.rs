//! One hypercall's registration, and the input its handler reads.

use cellgov_mem::GuestMemory;
use cellgov_time::GuestTicks;

use super::interrupt::raise::{Caller, RaiseOrigin};
use super::state::GroupStates;
use crate::answer::HypercallDisposition;
use crate::device_line::DeviceLines;
use crate::identity::ConsoleIdentity;
use crate::interprocessor::RunningThread;
use crate::request::{CallerTranslation, HypercallRequest};

/// What a handler reads besides the request.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HandlerInput<'a> {
    /// The firmware version the hypervisor answers for.
    pub(crate) firmware: Option<&'a str>,
    /// The state of each hypercall group.
    pub(crate) groups: &'a GroupStates,
    /// The caller's real address space, which holds the page table.
    pub(crate) storage: &'a GuestMemory,
    /// Whether the caller takes a page table load.
    pub(crate) caller: CallerTranslation,
    /// The registers of the calling thread, or `None` for a unit that gives
    /// none.
    pub(crate) registers: Option<RunningThread>,
    /// The device interrupt id of each routed register file line.
    pub(crate) lines: &'a DeviceLines,
    /// The console identity the hypervisor serves.
    pub(crate) identity: &'a ConsoleIdentity,
    /// Whether a GPU method gives the request, and no thread does; see
    /// [`crate::group::gpu::software_method`].
    pub(crate) from_gpu: bool,
}

impl HandlerInput<'_> {
    /// What runs an event that the handler of `request` gives.
    pub(crate) fn origin(&self, request: &HypercallRequest) -> RaiseOrigin {
        let origin = RaiseOrigin::from(request);
        if self.from_gpu {
            return RaiseOrigin {
                caller: Caller::Device,
                ..origin
            };
        }
        origin
    }
}

/// A handler: the disposition of a request from its input.
pub(crate) type Handler = fn(&HypercallRequest, &HandlerInput<'_>) -> HypercallDisposition;

/// One hypercall that a group answers.
///
/// A registration makes its number answered. The dispatch, the answered
/// numbers and the census's answered column all read the registrations.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Hypercall {
    /// The number the caller puts in r11.
    pub(crate) number: u64,
    /// The name of the call. It is the call table's name for the number
    /// when the table gives one that is not `undocumented_function_N`;
    /// otherwise it is the name CellGov gives the call.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the registration guard reads the name")
    )]
    pub(crate) name: &'static str,
    /// The guest time the call charges, or `None` when no capture times
    /// it.
    pub(crate) cost: Option<GuestTicks>,
    /// The handler that answers the call.
    pub(crate) handler: Handler,
}
