//! Hypercall 64, `set_spe_transition_notifier`, and the transition
//! notifier that the hypervisor keeps for each logical SPE.
//!
//! lv1 keeps the notifier in the SPE object: the event receive port at
//! +144 and the mask at +152; see [`cellgov_ps3_abi::lv1::spe`]. So the
//! hypervisor keeps the notifier of each SPE, and hashes it.
//!
//! lv1 looks up the SPE and the port in the partition's object table. So
//! the handler reads the objects of that table that CellGov holds.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::SET_SPE_TRANSITION_NOTIFIER;
use cellgov_ps3_abi::lv1::spe::{
    logical_spe_constructed_flags, spe_transition_notifier_handler, LOGICAL_SPE_TYPE_1,
    LOGICAL_SPE_TYPE_1_TRANSITION_MASK, SET_SPE_TRANSITION_NOTIFIER_MASK_R3,
    SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3, SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3,
    SPE_CALL_BUSY_BITS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::{SpeChange, LOGICAL_SPE_NOTIFIER_SOURCE};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: SET_SPE_TRANSITION_NOTIFIER,
    name: "set_spe_transition_notifier",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        set_notifier(request, input.firmware, &table)
    },
}];

/// The transition notifier of one logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionNotifier {
    /// The spe id.
    pub spe: u64,
    /// The id of the event receive port, which lv1 keeps at +144 of the
    /// SPE.
    pub port: u64,
    /// The mask, which lv1 keeps at +152 of the SPE.
    pub mask: u64,
}

/// Fields 1 to 3: the spe id, the port id and the mask.
impl LaneValue for TransitionNotifier {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.port);
        lanes.lane(3, 0, self.mask);
    }
}

/// The transition notifier of each logical SPE, by spe id.
///
/// An SPE with no notifier has no port and the mask 0, as the SPE
/// constructor leaves it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TransitionNotifierState {
    notifiers: BTreeMap<u64, TransitionNotifier>,
}

impl TransitionNotifierState {
    /// Each notifier, by its spe id.
    pub fn notifiers(&self) -> &BTreeMap<u64, TransitionNotifier> {
        &self.notifiers
    }

    /// Keeps `notifier` in place of the notifier of its SPE.
    pub(crate) fn set(&mut self, notifier: TransitionNotifier) {
        self.notifiers.insert(notifier.spe, notifier);
    }

    /// Removes the notifier of the SPE `spe`.
    pub(crate) fn clear(&mut self, spe: u64) {
        self.notifiers.remove(&spe);
    }

    /// The sync-state terms of the notifiers.
    ///
    /// Each notifier is one object of the lane source
    /// `LOGICAL_SPE_NOTIFIER_SOURCE`, keyed by its index in spe id order.
    /// A state with no notifier adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.notifiers.values())
            .fold(0u128, |sum, (index, notifier)| {
                sum.wrapping_add(lanes::value_term(
                    LOGICAL_SPE_NOTIFIER_SOURCE,
                    index,
                    notifier,
                ))
            })
    }
}

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

fn no_entry(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 64: the transition notifier of the SPE r3 gets the mask r4
/// and the event receive port r5, with r4 to r10 cleared.
///
/// The answers:
/// - r3 names a port, an irq outlet, an address space, the logical PPE or
///   a released id: [`SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3`]. lv1
///   does not read r4 or r5 on this path.
/// - r5 = 0: success, and the SPE has no notifier. lv1 does not read r4.
/// - r5 names an SPE, an irq outlet, an address space, the logical PPE or
///   a released id: [`SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3`].
/// - r4 has a bit that a type 1 SPE does not accept:
///   [`SET_SPE_TRANSITION_NOTIFIER_MASK_R3`].
/// - otherwise: success, and the SPE keeps the notifier.
///
/// No failure changes the notifier. lv1's call function calls the method
/// only when the SPE's doubleword at +184 has no bit of
/// `SPE_CALL_BUSY_BITS`. The handler reads the value that the SPE's type
/// worker gives it from `logical_spe_constructed_flags`. No call that
/// CellGov answers changes that value afterwards.
///
/// Each event receive port that the hypervisor holds passes lv1's two
/// state checks on r5 [OFW-4.93 lv1 a:0x2FCDE4-0x2FCE34]:
/// - The construct stores the port's word at +136
///   [OFW-4.93 lv1 a:0x2E2538-0x2E2540] [OFW-4.93 lv1 a:0x2DF664]. The
///   word is 0x3298D2 [OFW-4.93 lv1 a:0x358164], which is also the word
///   that the check compares [OFW-4.93 lv1 a:0x358DF4]. No other port
///   path stores +136.
/// - The construct sets the byte at +148 to 1 when the object constructor
///   gives the port its id [OFW-4.93 lv1 a:0x2DF680-0x2DF694]. Only the
///   destroy clears +148, and the destroy also frees the id
///   [OFW-4.93 lv1 a:0x2E003C-0x2E00F0].
///
/// The partition's object table holds objects that the hypervisor does
/// not keep. So the call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - r5 is not 0 and names no object that CellGov holds;
/// - r5 is 0 or names a port, and the SPE's type has no +184 doubleword
///   that a read gives;
/// - r5 is not 0 and the SPE is not type 1, whose accepted mask no read
///   gives.
pub(crate) fn set_notifier(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_transition_notifier_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE transition notifier call at a firmware whose lv1 handler is not read",
        );
    };
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return no_entry(SET_SPE_TRANSITION_NOTIFIER_SPE_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE transition notifier call whose spe id names no object CellGov holds",
            )
        }
    };
    // lv1 tests +184 in its call function, after the r5 checks.
    let unread_gate = logical_spe_constructed_flags(firmware, spe.spe_type)
        .filter(|flags| flags & SPE_CALL_BUSY_BITS == 0)
        .is_none();
    let gate_refusal = || {
        refuse(
            request,
            "an SPE transition notifier call on an SPE whose type's +184 doubleword no read gives clear of the call function's busy bits",
        )
    };
    let port = request.r(5);
    if port == 0 {
        if unread_gate {
            return gate_refusal();
        }
        let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
        answer.push_change(SpeChange::NotifierCleared(spe.id));
        return HypercallDisposition::Answered(answer);
    }
    match table.held(firmware, port) {
        Some(HeldObject::Port) => {}
        Some(_) => return no_entry(SET_SPE_TRANSITION_NOTIFIER_PORT_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE transition notifier call whose port id names no object CellGov holds",
            )
        }
    }
    if unread_gate {
        return gate_refusal();
    }
    if spe.spe_type != LOGICAL_SPE_TYPE_1 {
        return refuse(
            request,
            "an SPE transition notifier call on an SPE whose type's accepted mask no read gives",
        );
    }
    let mask = request.r(4);
    if mask & !LOGICAL_SPE_TYPE_1_TRANSITION_MASK != 0 {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            SET_SPE_TRANSITION_NOTIFIER_MASK_R3,
            [],
        ));
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(SpeChange::NotifierSet(TransitionNotifier {
        spe: spe.id,
        port,
        mask,
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/transition_notifier_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/transition_notifier_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/transition_notifier_capture_tests.rs"]
mod capture_tests;

#[cfg(test)]
#[path = "tests/transition_notifier_class_tests.rs"]
mod class_tests;
