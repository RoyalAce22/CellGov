//! Hypercall 99, `authenticate_program_segment`, and the request that each
//! type 1 SPE runs.
//!
//! lv1 starts the SPE in the call and returns at once. The events of the
//! request come later; see [`super::segment_completion`].

use std::collections::BTreeMap;

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::call::AUTHENTICATE_PROGRAM_SEGMENT;
use cellgov_ps3_abi::lv1::spe::authenticate::{
    authenticate_program_segment_handler, AUTHENTICATE_PROGRAM_SEGMENT_NO_ENTRY_R3,
    AUTHENTICATE_PROGRAM_SEGMENT_WRONG_STATE_R3, SPE_COMPLETION_CODE_OFFSET,
    SPE_COMPLETION_ERROR_OFFSET, SPE_COMPLETION_STATUS_OFFSET, SPE_START_EVENTS,
    SPE_START_INTERRUPT_MASKS, SPE_START_ZEROED_COPY_OFFSETS,
};
use cellgov_ps3_abi::lv1::spe::{
    logical_spe_constructed_flags, LOGICAL_SPE_ENABLED_STATUS, LOGICAL_SPE_TYPE_1_STATE,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::segment_load::{SegmentChange, SegmentLoad};
use super::shadow::write_status;
use super::{InterruptMask, LogicalSpe, SpeChange, SpeState, SPE_REQUEST_SOURCE};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: AUTHENTICATE_PROGRAM_SEGMENT,
    name: "authenticate_program_segment",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        authenticate(
            request,
            input.firmware,
            &table,
            input.groups.spe(),
            input.storage,
        )
    },
}];

/// The request that one type 1 SPE runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpeRequest {
    /// The spe id.
    pub spe: u64,
    /// The effective address of the request's parameter block, from r4 of
    /// the call.
    pub block: u64,
}

/// Fields 1 and 2: the spe id and the parameter block's address.
impl LaneValue for SpeRequest {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.block);
    }
}

/// The request of each running type 1 SPE, by spe id.
///
/// lv1 can also hold a request on a run list, while another request holds
/// the physical SPU. The state keeps no such request. Of the calls that
/// CellGov answers, only the start of a type 1 SPE takes that SPU, and
/// `construct_logical_spe` gives the partition one type 1 SPE at most.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpeRequestState {
    requests: BTreeMap<u64, SpeRequest>,
}

impl SpeRequestState {
    /// Each running request, by its spe id.
    pub fn requests(&self) -> &BTreeMap<u64, SpeRequest> {
        &self.requests
    }

    /// Whether the SPE with the spe id `spe` runs a request.
    pub(crate) fn runs(&self, spe: u64) -> bool {
        self.requests.contains_key(&spe)
    }

    /// Keeps `request` as the request that its SPE runs.
    pub(crate) fn start(&mut self, request: SpeRequest) {
        self.requests.insert(request.spe, request);
    }

    /// Removes the request of the SPE `spe`, which ended.
    pub(crate) fn end(&mut self, spe: u64) {
        self.requests.remove(&spe);
    }

    /// The sync-state terms of the requests.
    ///
    /// Each request is one object of the lane source `SPE_REQUEST_SOURCE`,
    /// keyed by its index in spe id order. A state with no request adds no
    /// term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.requests.values())
            .fold(0u128, |sum, (index, request)| {
                sum.wrapping_add(lanes::value_term(SPE_REQUEST_SOURCE, index, request))
            })
    }
}

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// `answer`, or the refusal `what` when `answer` is a success for an SPE
/// r3 that runs a request.
///
/// Use it for a call whose success CellGov models only for an SPE that
/// holds no physical SPU. A failure of the call stays, because lv1 returns
/// it before it reads the SPE's state.
pub(super) fn unless_running(
    request: &HypercallRequest,
    group: &SpeState,
    answer: HypercallDisposition,
    what: &'static str,
) -> HypercallDisposition {
    match &answer {
        HypercallDisposition::Answered(success)
            if success.r3 == zero_extended(LV1_SUCCESS)
                && group.enabled().requests().runs(request.r(3)) =>
        {
            refuse(request, what)
        }
        _ => answer,
    }
}

/// Hypercall 99: the type 1 SPE r3 runs the request whose parameter block
/// is at the effective address r4, with r4 to r10 cleared.
///
/// The answers, in lv1's order:
/// - r3 names an SPE of another type, an event receive port, an irq
///   outlet, an address space, the logical PPE or a released id:
///   [`AUTHENTICATE_PROGRAM_SEGMENT_NO_ENTRY_R3`].
/// - r3 names a type 1 SPE that runs a request:
///   [`AUTHENTICATE_PROGRAM_SEGMENT_WRONG_STATE_R3`].
/// - r3 names another type 1 SPE: 0. The answer carries these changes:
///   - the SPE's request, whose first step is due after
///     [`STEP_TIME`](super::segment_load::STEP_TIME);
///   - the mask of each interrupt class, from [`SPE_START_INTERRUPT_MASKS`];
///   - [`LOGICAL_SPE_ENABLED_STATUS`] in the status doubleword of the
///     shadow page;
///   - 0 in each doubleword of [`SPE_START_ZEROED_COPY_OFFSETS`] of the
///     shadow page;
///   - 0 in the completion code, the completion error and the completion
///     status of the shadow page.
///
/// The success assumes that the partition has an `ss.laid` node and that no
/// other part of lv1 holds the physical SPU. CellGov infers both: the 4.93
/// kernel panics on any other status, and the console loads SELFs with these
/// calls.
///
/// lv1 does not read the parameter block, and neither does the answer.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +192 of an SPE of that type;
/// - r3 names another object than a type 1 SPE, and the hypervisor never
///   held a type 1 SPE;
/// - the mask of the SPE's transition notifier has a bit of
///   [`SPE_START_EVENTS`], so lv1 sends an event to its port;
/// - no storage holds the SPE's shadow page.
///
/// Facts: `hcall:authenticate_program_segment`, `topic:lv1.spe.start_method_of_a_type_1_spe`,
/// `lv1.spe.self_request_hypercall_99_failure`, `lv1.partition.logical_partition_ids.2`.
fn authenticate(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
    group: &SpeState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| authenticate_program_segment_handler(fw).is_some())
    else {
        return refuse(
            request,
            "an SPE segment request at a firmware whose lv1 handler is not read",
        );
    };
    let type_1_spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => {
            match logical_spe_constructed_flags(firmware, spe.spe_type) {
                Some(LOGICAL_SPE_TYPE_1_STATE) => Some(spe),
                Some(_) => None,
                None => return refuse(
                    request,
                    "an SPE segment request on an SPE whose type's +192 doubleword no read gives",
                ),
            }
        }
        Some(_) => None,
        None => {
            return refuse(
                request,
                "an SPE segment request whose spe id names no object CellGov holds",
            )
        }
    };
    let Some(spe) = type_1_spe else {
        // Before its lookup, lv1's worker makes the caller's partition check
        // and tests a flag of a global object
        // [OFW-4.93 lv1 a:0x31C20C-0x31C234]. Only a type 1 construct answer
        // shows that both checks pass.
        if !table.spes.type_1_constructed() {
            return refuse(
                request,
                "an SPE segment request on an object other than a type 1 SPE before any type 1 construct answer, so the worker's flag check is not known to pass",
            );
        }
        return status(AUTHENTICATE_PROGRAM_SEGMENT_NO_ENTRY_R3);
    };
    if group.enabled().requests().runs(spe.id) {
        return status(AUTHENTICATE_PROGRAM_SEGMENT_WRONG_STATE_R3);
    }
    let notifier = group.notifiers().notifiers().get(&spe.id);
    if notifier.is_some_and(|notifier| notifier.mask & SPE_START_EVENTS != 0) {
        return refuse(
            request,
            "an SPE segment request on an SPE whose transition notifier takes an event of the start, which CellGov does not send",
        );
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if let Err(error) = start_shadow_page(request, storage, spe, &mut answer) {
        return error.refusal(request);
    }
    for (class, mask) in (0u64..).zip(SPE_START_INTERRUPT_MASKS) {
        answer.push_change(SpeChange::InterruptMaskSet(InterruptMask {
            spe: spe.id,
            class,
            mask,
        }));
    }
    answer.push_change(SpeChange::RequestStarted(SpeRequest {
        spe: spe.id,
        block: request.r(4),
    }));
    let timeout = group.timeouts().timeouts().get(&spe.id);
    let load = SegmentLoad::started(request, timeout.map_or(0, |timeout| timeout.limit));
    answer.push_change(SegmentChange::Started(Box::new(load)));
    HypercallDisposition::Answered(answer)
}

/// Adds to `answer` the writes of the start of `spe` to its shadow page,
/// in lv1's order.
///
/// # Errors
///
/// Returns the refusal text when `storage` does not hold one of the words.
fn start_shadow_page(
    request: &HypercallRequest,
    storage: &GuestMemory,
    spe: &LogicalSpe,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    write_status(request, storage, spe, LOGICAL_SPE_ENABLED_STATUS, answer)?;
    let copies = SPE_START_ZEROED_COPY_OFFSETS.map(|offset| (offset, 8));
    for (offset, bytes) in copies.into_iter().chain([
        (SPE_COMPLETION_CODE_OFFSET, 8),
        (SPE_COMPLETION_ERROR_OFFSET, 4),
        (SPE_COMPLETION_STATUS_OFFSET, 4),
    ]) {
        let zeros = vec![0; bytes];
        let address = GuestAddr::new(spe.shadow_real + offset);
        let range = ByteRange::new(address, zeros.len() as u64)
            .filter(|range| storage.holds(range.start().raw(), range.length()))
            .ok_or(UnmodelledError::new(
                "an SPE whose shadow page's words that the start zeroes CellGov holds no storage for",
            ))?;
        answer.effects.push(Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(zeros),
            source: request.unit,
            source_time: request.tick,
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/authenticate_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/authenticate_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/authenticate_running_tests.rs"]
mod running_tests;
