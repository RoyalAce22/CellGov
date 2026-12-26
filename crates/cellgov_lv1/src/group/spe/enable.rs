//! Hypercall 207, `enable_logical_spe`, and the physical SPU that the
//! hypervisor gave each logical SPE.
//!
//! lv1 enables only a type 0 SPE. It keeps the index of the physical SPU
//! at +224 of the SPE object; see [`cellgov_ps3_abi::lv1::spe`].

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::ENABLE_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{
    enable_logical_spe_handler, logical_spe_constructed_flags, ENABLE_LOGICAL_SPE_BUSY_R3,
    ENABLE_LOGICAL_SPE_EVENTS, ENABLE_LOGICAL_SPE_NO_ENTRY_R3, ENABLE_LOGICAL_SPE_STATE,
    ENABLE_LOGICAL_SPE_WRONG_STATE_R3, LOGICAL_SPE_ENABLED_STATUS,
    LOGICAL_SPE_TYPE_0_ENABLED_FLAGS, LOGICAL_SPE_TYPE_1_RUNNING_FLAGS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::shadow::{write_status, zero_copies};
use super::{
    LogicalSpe, SpeChange, SpeRequest, SpeRequestState, SpeState, LOGICAL_SPE_ENABLED_SOURCE,
};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: ENABLE_LOGICAL_SPE,
    name: "enable_logical_spe",
    cost: None,
    handler: |request, input| {
        enable(
            request,
            input.firmware,
            &PlugState::of(input),
            input.groups.spe(),
        )
    },
}];

/// One enabled logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnabledSpe {
    /// The spe id.
    pub spe: u64,
    /// The index of the physical SPU, which lv1 keeps at +224 of the SPE.
    pub spu: u64,
}

/// Fields 1 and 2: the spe id and the physical SPU's index.
impl LaneValue for EnabledSpe {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.spu);
    }
}

/// Each logical SPE that lv1 gave a physical SPU: each enabled type 0 SPE,
/// and each type 1 SPE that runs a request.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EnabledSpeState {
    enabled: BTreeMap<u64, EnabledSpe>,
    requests: SpeRequestState,
}

impl EnabledSpeState {
    /// The request of each running type 1 SPE.
    pub fn requests(&self) -> &SpeRequestState {
        &self.requests
    }

    /// Keeps `request` as the request that its type 1 SPE runs.
    pub(crate) fn start(&mut self, request: SpeRequest) {
        self.requests.start(request);
    }

    /// Ends the request of the type 1 SPE `spe`. The SPE then holds its
    /// constructed doubleword at +184 again.
    pub(crate) fn end(&mut self, spe: u64) {
        self.requests.end(spe);
    }

    /// Each enabled SPE, by its spe id.
    pub fn enabled(&self) -> &BTreeMap<u64, EnabledSpe> {
        &self.enabled
    }

    /// Whether an SPE holds the physical SPU `spu`.
    pub(crate) fn holds_spu(&self, spu: u64) -> bool {
        self.enabled.values().any(|enabled| enabled.spu == spu)
    }

    /// The doubleword at +184 of the SPE `spe` at the firmware version
    /// `firmware`, or `None` when no read gives it.
    ///
    /// Of the calls that CellGov answers, only `construct_logical_spe`,
    /// `enable_logical_spe` and `authenticate_program_segment` set this
    /// doubleword.
    pub(super) fn flags(&self, firmware: &str, spe: &LogicalSpe) -> Option<u64> {
        if self.requests.runs(spe.id) {
            Some(LOGICAL_SPE_TYPE_1_RUNNING_FLAGS)
        } else if self.enabled.contains_key(&spe.id) {
            enable_logical_spe_handler(firmware).map(|_| LOGICAL_SPE_TYPE_0_ENABLED_FLAGS)
        } else {
            logical_spe_constructed_flags(firmware, spe.spe_type)
        }
    }

    /// Keeps `enabled`.
    pub(crate) fn set(&mut self, enabled: EnabledSpe) {
        self.enabled.insert(enabled.spe, enabled);
    }

    /// Takes back the physical SPU of the SPE with the spe id `spe`, which
    /// a destruct call destroyed.
    pub(crate) fn remove_spe(&mut self, spe: u64) {
        self.enabled.remove(&spe);
    }

    /// The sync-state terms of the enabled SPEs and the requests.
    ///
    /// Each enabled SPE is one object of the lane source
    /// `LOGICAL_SPE_ENABLED_SOURCE`, keyed by its index in spe id order.
    /// A state with no enabled SPE and no request adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..).zip(self.enabled.values()).fold(
            self.requests.sync_term(),
            |sum, (index, enabled)| {
                sum.wrapping_add(lanes::value_term(
                    LOGICAL_SPE_ENABLED_SOURCE,
                    index,
                    enabled,
                ))
            },
        )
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

/// Hypercall 207: the SPE r3 gets the physical SPU r4, with r4 to r10
/// cleared.
///
/// The answers, in lv1's order:
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`].
/// - r3 names an SPE of another type than 0:
///   [`ENABLE_LOGICAL_SPE_NO_ENTRY_R3`]. Its doubleword at +192 is not
///   [`ENABLE_LOGICAL_SPE_STATE`], and no SPE call that the hypervisor
///   answers changes +192.
/// - an earlier call enabled the SPE:
///   [`ENABLE_LOGICAL_SPE_WRONG_STATE_R3`].
/// - another SPE holds the physical SPU: [`ENABLE_LOGICAL_SPE_BUSY_R3`].
/// - otherwise: success. The SPE keeps the physical SPU, and the answer makes
///   these stores to its shadow page, in lv1's order:
///   1. 0 in each doubleword of [`SPE_START_ZEROED_COPY_OFFSETS`];
///   2. [`LOGICAL_SPE_ENABLED_STATUS`] in the status doubleword.
///
///   Before both, lv1 stores 2 in the status doubleword. The answer omits
///   that store, because the same call replaces the 2.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +192 of an SPE of that type;
/// - r4 is an index that no console boot gave a type 0 SPE, because lv1's
///   count of physical SPUs is not known;
/// - the mask of the SPE's transition notifier has a bit of
///   [`ENABLE_LOGICAL_SPE_EVENTS`], so lv1 sends an event to its port;
/// - no storage holds one of the doublewords of the shadow page.
///
/// [`SPE_START_ZEROED_COPY_OFFSETS`]: cellgov_ps3_abi::lv1::spe::authenticate::SPE_START_ZEROED_COPY_OFFSETS
///
/// Facts: `topic:lv1.spe.enable_method_of_a_type_0_spe`,
/// `topic:lv1.spe.execution_status_of_an_spe`.
pub(crate) fn enable(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    group: &SpeState,
) -> HypercallDisposition {
    let handler = firmware.and_then(enable_logical_spe_handler);
    let Some(handler) = handler else {
        return refuse(
            request,
            "an SPE enable call at a firmware whose lv1 handler is not read",
        );
    };
    let table = ObjectTable {
        ports: state.ports,
        spes: state.spes,
        spaces: state.spaces,
    };
    let spe = match table.held(handler.firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return status(ENABLE_LOGICAL_SPE_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE enable call whose spe id names no object CellGov holds",
            )
        }
    };
    // A new SPE holds the same doubleword at +184 and +192.
    match logical_spe_constructed_flags(handler.firmware, spe.spe_type) {
        Some(ENABLE_LOGICAL_SPE_STATE) => {}
        Some(_) => return status(ENABLE_LOGICAL_SPE_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE enable call on an SPE whose type's +192 doubleword no read gives",
            )
        }
    }
    if group.enabled().enabled().contains_key(&spe.id) {
        return status(ENABLE_LOGICAL_SPE_WRONG_STATE_R3);
    }
    let spu = request.r(4);
    if spu >= handler.spus {
        return refuse(
            request,
            "an SPE enable call for a physical SPU that no console boot gave a type 0 SPE",
        );
    }
    if group.enabled().holds_spu(spu) {
        return status(ENABLE_LOGICAL_SPE_BUSY_R3);
    }
    let notifier = group.notifiers().notifiers().get(&spe.id);
    if notifier.is_some_and(|notifier| notifier.mask & ENABLE_LOGICAL_SPE_EVENTS != 0) {
        return refuse(
            request,
            "an SPE enable call on an SPE whose transition notifier takes an event of the call, which CellGov does not send",
        );
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    let written = zero_copies(request, state.storage, spe, &mut answer).and_then(|()| {
        write_status(
            request,
            state.storage,
            spe,
            LOGICAL_SPE_ENABLED_STATUS,
            &mut answer,
        )
    });
    if let Err(error) = written {
        return error.refusal(request);
    }
    answer.push_change(SpeChange::Enabled(EnabledSpe { spe: spe.id, spu }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/enable_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/enable_class_tests.rs"]
mod class_tests;

#[cfg(test)]
#[path = "tests/enable_type_0_tests.rs"]
mod type_0_tests;

#[cfg(test)]
#[path = "tests/enable_console_tests.rs"]
mod console_tests;

#[cfg(test)]
#[path = "tests/enable_hash_tests.rs"]
mod hash_tests;
