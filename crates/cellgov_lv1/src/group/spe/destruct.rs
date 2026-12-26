//! Hypercall 54, `destruct_logical_spe`.
//!
//! lv1 destroys an SPE: it clears the SPE's transition notifier,
//! releases the SPE's id, and destroys the SPE's three irq outlets as
//! hypercall 121 does. See [`DESTRUCT_LOGICAL_SPE_HANDLERS`] for lv1's
//! steps.
//!
//! [`DESTRUCT_LOGICAL_SPE_HANDLERS`]: cellgov_ps3_abi::lv1::spe::DESTRUCT_LOGICAL_SPE_HANDLERS

use cellgov_ps3_abi::lv1::call::DESTRUCT_LOGICAL_SPE;
use cellgov_ps3_abi::lv1::spe::{
    destruct_logical_spe_handler, game_os_spe_by_id, DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3,
    LOGICAL_SPE_AREA_SIZE, LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_1,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::shadow::{physical_area, write_status};
use super::{EnabledSpe, SpeChange, SpeState};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::bitmap::IrqStateBitmapState;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::group::interrupt::raise;
use crate::group::interrupt::InterruptChange;
use crate::group::memory::page_table::maps_real;
use crate::group::state::StateChange;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: DESTRUCT_LOGICAL_SPE,
    name: "destruct_logical_spe",
    cost: None,
    handler: |request, input| {
        destruct(
            request,
            input.firmware,
            &PlugState::of(input),
            input.groups.spe(),
        )
    },
}];

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what,
    })
}

/// Hypercall 54: destroys the SPE r3, with r4 to r10 cleared.
///
/// For a type 0 or type 1 SPE that the hypervisor holds, r3 gets 0. The
/// answer carries these changes:
/// - for an enabled SPE, a status doubleword of 0 in its shadow page;
/// - the removal of the SPE's transition notifier, when the SPE holds
///   one, so that no notifier names the port;
/// - the removal of the SPE, with its run time limit, its interrupt masks,
///   its SLB entries and its physical SPU, which another SPE can then get;
/// - the release of the SPE's id;
/// - for each irq outlet of the SPE, lv1's clear of the plug's bit when
///   the outlet is connected (see [`raise::clear`]), and the removal of
///   the outlet, whose id the hypervisor keeps as released.
///
/// lv1's lock helper returns [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`] for an
/// SPE with [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]. No SPE that the hypervisor
/// holds has that bit, and the answer does not model that return.
///
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]: cellgov_ps3_abi::lv1::spe::DESTRUCT_LOGICAL_SPE_BUSY_BIT
///
/// The answer sends no event on the notifier's port.
/// The model holds no watcher entries for the SPE.
///
/// r3 gets [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`], with r4 to r10 cleared,
/// when r3 names an event receive port, an irq outlet, an address space,
/// the logical PPE or a released id. Each fails the handler's class step.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - r3 names an SPE with a type other than 0 and 1, whose teardown no read
///   gives;
/// - no source gives the SPE's irq outlets, or the hypervisor does not
///   hold one of them;
/// - a valid page table entry maps a page of an enabled SPE's area, because
///   lv1 removes the entry and no read gives the bytes that it leaves;
/// - a device owns a byte of a page table when the SPE is enabled;
/// - no storage holds the status doubleword of an outlet's plug, or of an
///   enabled SPE's shadow page.
///
/// Facts: `hcall:destruct_logical_spe`, `topic:lv1.spe.type_0_teardown`,
/// `topic:lv1.spe.execution_status_of_an_spe`,
/// `lv1.destruct_logical_spe.region_teardown_unmaps`.
pub(crate) fn destruct(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    group: &SpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| destruct_logical_spe_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE destruct call at a firmware whose lv1 handler is not read",
        );
    };
    let id = request.r(3);
    let table = ObjectTable {
        ports: state.ports,
        spes: state.spes,
        spaces: state.spaces,
    };
    let spe = match table.held(firmware, id) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => {
            return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3,
                [],
            ))
        }
        None => {
            return refuse(
                request,
                "an SPE destruct call whose spe id names no object CellGov holds",
            )
        }
    };
    if !matches!(spe.spe_type, LOGICAL_SPE_TYPE_0 | LOGICAL_SPE_TYPE_1) {
        return refuse(
            request,
            "an SPE destruct call on an SPE whose type's teardown no read gives",
        );
    }
    let Some(call) = game_os_spe_by_id(firmware, id) else {
        return refuse(
            request,
            "an SPE destruct call on an SPE whose irq outlets no source gives",
        );
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if let Some(enabled) = group.enabled().enabled().get(&id) {
        if let Some(refusal) = mapped_area_refusal(request, firmware, state, enabled) {
            return refusal;
        }
        // Each teardown writes 0 to the status doubleword of the shadow page
        // [OFW-4.93 lv1 a:0x2F97A0-0x2F97AC]. Only an enabled SPE's
        // doubleword holds another value.
        if let Err(error) = write_status(request, state.storage, spe, 0, &mut answer) {
            return error.refusal(request);
        }
    }
    // Both teardowns drop the reference of the notifier's port at +144 and
    // store 0 there: type 0 [OFW-4.93 lv1 a:0x2FB46C-0x2FB47C] and type 1
    // [OFW-4.93 lv1 a:0x315DD0-0x315DE4].
    if group.notifiers().notifiers().contains_key(&id) {
        answer.push_change(SpeChange::NotifierCleared(id));
    }
    answer.push_change(SpeChange::Destructed(id));
    answer.push_change(InterruptChange::IdReleased(id));
    match destruct_outlets(request, &call.outlets, state, &mut answer) {
        Ok(()) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
    }
}

/// The refusal of a destruct of the SPE `enabled` while a valid page table
/// entry can map a page of its area, or `None` when no entry maps one.
///
/// [`shadow::region_page`](super::shadow::region_page) maps no page of an
/// area whose real address no source gives.
fn mapped_area_refusal(
    request: &HypercallRequest,
    firmware: &str,
    state: &PlugState<'_>,
    enabled: &EnabledSpe,
) -> Option<HypercallDisposition> {
    let area = physical_area(firmware, enabled)?;
    let reals = area..area + LOGICAL_SPE_AREA_SIZE;
    match maps_real(state.storage, state.spaces, &reals) {
        Ok(false) => None,
        Ok(true) => Some(refuse(
            request,
            "an SPE destruct call on an SPE whose area a page table entry maps, \
             which lv1 removes and CellGov does not",
        )),
        Err(unread) => Some(unread.refusal(
            request,
            "an SPE destruct call's page table search",
            "an SPE destruct call with no storage for a page table",
        )),
    }
}

/// Adds to `answer` the clear of each outlet's plug bit and the removal of
/// each outlet, in the order of `outlets`.
///
/// lv1 destroys the three outlets one after another
/// [OFW-4.93 lv1 a:0x2FB17C-0x2FB194], so each clear reads the status
/// shadow that the clears before it left. Two outlets on plugs of one
/// thread can share a status doubleword.
fn destruct_outlets(
    request: &HypercallRequest,
    outlets: &[u64],
    state: &PlugState<'_>,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let mut bitmaps = state.bitmaps.clone();
    for &outlet_id in outlets {
        let Some(&outlet) = state.ports.outlet(outlet_id) else {
            return Err(UnmodelledError::new(
                "an SPE destruct call on an SPE whose irq outlet the hypervisor does not hold",
            ));
        };
        if let Some(key) = outlet.connection {
            let before = answer.changes.len();
            raise::clear(request, &bitmaps, state.storage, key, outlet.plug, answer)?;
            carry_shadow_writes(&mut bitmaps, &answer.changes[before..]);
        }
        answer.push_change(InterruptChange::OutletDestructed(outlet_id));
    }
    Ok(())
}

fn carry_shadow_writes(bitmaps: &mut IrqStateBitmapState, changes: &[StateChange]) {
    for change in changes {
        let StateChange::Interrupt(change) = change else {
            continue;
        };
        if let InterruptChange::StatusShadow(write) = **change {
            bitmaps.write_shadow(write);
        }
    }
}

#[cfg(test)]
#[path = "tests/destruct_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/destruct_mapped_area_tests.rs"]
mod mapped_area_tests;

#[cfg(test)]
#[path = "tests/destruct_notifier_tests.rs"]
mod notifier_tests;

#[cfg(test)]
#[path = "tests/destruct_class_tests.rs"]
mod class_tests;
