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
    LOGICAL_SPE_TYPE_1,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::transition_notifier::TransitionNotifierState;
use super::SpeChange;
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::bitmap::IrqStateBitmapState;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::group::interrupt::raise;
use crate::group::interrupt::InterruptChange;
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
            input.groups.spe().notifiers(),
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
/// For a type 1 SPE that the hypervisor holds, r3 gets 0. The answer
/// carries these changes, in lv1's order:
/// - the removal of the SPE's transition notifier, when the SPE holds
///   one, so that no notifier names the port;
/// - the removal of the SPE, with its run time limit and its interrupt
///   masks;
/// - the release of the SPE's id;
/// - for each irq outlet of the SPE, lv1's clear of the plug's bit when
///   the outlet is connected (see [`raise::clear`]), and the removal of
///   the outlet, whose id the hypervisor keeps as released.
///
/// lv1's helper returns [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`] when the
/// SPE's doubleword at +184 holds
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]. No SPE that the hypervisor holds has
/// that bit, by construction:
/// - Of the callers of the writer of +184 [OFW-4.93 lv1 a:0x2F9738], only
///   the three teardowns store a value with the bit: type 0
///   [OFW-4.93 lv1 a:0x2FB468], type 1 [OFW-4.93 lv1 a:0x315DE8-0x315DFC]
///   and type 2 [OFW-4.93 lv1 a:0x318620]. A teardown is slot +40 of its
///   type's method table: type 0 [OFW-4.93 lv1 a:0x362850], type 1
///   [OFW-4.93 lv1 a:0x363CA0] and type 2 [OFW-4.93 lv1 a:0x363CE0]. Each
///   type's worker stores that table at +0 after the constructor returns
///   [OFW-4.93 lv1 a:0x2FB7DC-0x2FB7E4] [OFW-4.93 lv1 a:0x31594C-0x315954]
///   [OFW-4.93 lv1 a:0x318774-0x31877C]. Before that, and after a
///   destructor resets +0 [OFW-4.93 lv1 a:0x318250-0x318254], slot +40
///   of the table at +0 is the shared stub [OFW-4.93 lv1 a:0x2B9884].
///   The base table also holds that stub [OFW-4.93 lv1 a:0x3627A8]. The
///   destroy method of this call is the SPE code that calls that slot
///   [OFW-4.93 lv1 a:0x2FB0A0-0x2FB0B0]. The destroy method then
///   releases the id
///   [OFW-4.93 lv1 a:0x2FB168-0x2FB178], so a second call finds the id
///   released.
/// - lv1 also copies +192 into +184 with no mask
///   [OFW-4.93 lv1 a:0x2FACBC] [OFW-4.93 lv1 a:0x2FACE0]. Each of the
///   three teardowns calls that copy [OFW-4.93 lv1 a:0x2FB450]
///   [OFW-4.93 lv1 a:0x315ED8] [OFW-4.93 lv1 a:0x3185F4]. The SPE
///   constructor stores its r7 at +192 [OFW-4.93 lv1 a:0x2FA638]
///   [OFW-4.93 lv1 a:0x2FA6B4] and its r8 at +184
///   [OFW-4.93 lv1 a:0x2FA64C] [OFW-4.93 lv1 a:0x2FA6AC]. Its two callers
///   pass one value with no busy bit in r7 and r8: the type 1 worker
///   passes 0x0002_0000_0000_0000 [OFW-4.93 lv1 a:0x315928-0x315948], and
///   0x2FB284 passes its own r6 in r7 [OFW-4.93 lv1 a:0x2FB294]
///   [OFW-4.93 lv1 a:0x2FB2B4-0x2FB2BC] and its own r7 in r8
///   [OFW-4.93 lv1 a:0x2FB29C] [OFW-4.93 lv1 a:0x2FB2B8]. The two callers
///   of 0x2FB284 give its r6 and r7 0x0001_0000_0000_0000 (type 0)
///   [OFW-4.93 lv1 a:0x2FB7B8-0x2FB7D8] and 0x0003_0000_0000_0000 (type 2)
///   [OFW-4.93 lv1 a:0x318750-0x318770].
/// - The helper does not return a status for the other two busy bits. For
///   bit 37 it waits until the bit clears [OFW-4.93 lv1 a:0x2F9B9C-0x2F9BC0],
///   and for bit 38 it tests the bits again [OFW-4.93 lv1 a:0x2F9A98]. Bit
///   37 is set by the function that drops the SPE's lock for a wait
///   [OFW-4.93 lv1 a:0x2F9804-0x2F9830], and cleared by the function that
///   takes the lock back [OFW-4.93 lv1 a:0x2F985C]
///   [OFW-4.93 lv1 a:0x2F9920-0x2F992C]. The three teardowns and four
///   other methods call that pair, as the type 1 teardown does
///   [OFW-4.93 lv1 a:0x315E08] [OFW-4.93 lv1 a:0x315E68]. Type 1 code
///   also sets bit 37 in five other places, such as
///   [OFW-4.93 lv1 a:0x316344-0x316354], and clears it in one
///   [OFW-4.93 lv1 a:0x3169C0-0x3169DC]. Bit 38 is set and cleared inside
///   one call of the same function [OFW-4.93 lv1 a:0x2F96CC-0x2F96DC]
///   [OFW-4.93 lv1 a:0x2F9634-0x2F9648].
///
/// [`DESTRUCT_LOGICAL_SPE_BUSY_BIT`]: cellgov_ps3_abi::lv1::spe::DESTRUCT_LOGICAL_SPE_BUSY_BIT
///
/// The answer sends no event on the notifier's port. lv1's destroy
/// method calls each entry of the SPE's list at +88 with the code 2
/// before the teardown, and with the code 3 after it
/// [OFW-4.93 lv1 a:0x2FB03C-0x2FB114]. The only atomic push onto a list
/// head at +88 in lv1 adds an entry whose target returns for each code
/// other than 3 [OFW-4.93 lv1 a:0x3935F8-0x393610]
/// [OFW-4.93 lv1 a:0x3948DC-0x3948E4]. Before the code 3 calls, the type 1
/// teardown sets the notifier port at +144 to 0
/// [OFW-4.93 lv1 a:0x315DD0-0x315DDC], and the notifier send returns
/// without an event when that port is 0 [OFW-4.93 lv1 a:0x2F997C-0x2F9984].
///
/// The answer cancels no watcher. For code 3 the entry's target unlinks
/// and releases its owner [OFW-4.93 lv1 a:0x394730]. No SPE that the
/// hypervisor holds has such an entry, by construction:
/// - The constructor that pushes the entry [OFW-4.93 lv1 a:0x393524] has
///   one caller [OFW-4.93 lv1 a:0x394B60]. That caller has two callers
///   [OFW-4.93 lv1 a:0x39023C] [OFW-4.93 lv1 a:0x3960A4]. Each chain up
///   from them has one call site per function. Each chain ends in the
///   handler of hypercall 156 [OFW-4.93 lv1 a:0x391DE4]
///   [OFW-4.93 lv1 a:0x39ADD0] or of hypercall 145
///   [OFW-4.93 lv1 a:0x396C5C] [OFW-4.93 lv1 a:0x39E630].
///   No word in the image points to the descriptor of a function in these
///   chains, other than the TOC slots of the two handlers.
/// - A static initializer stores the two handlers in the records for 145
///   and 156 [OFW-4.93 lv1 a:0x397614] [OFW-4.93 lv1 a:0x39766C]. For
///   each record, lv1 writes the code address of the record's handler
///   into the slot of the record's number in the hypercall table
///   [OFW-4.93 lv1 a:0x3AF43C-0x3AF478].
/// - lv1 then puts the Invalid HV Call function in the slots of 140 to
///   157 and 243 [OFW-4.93 lv1 a:0x3152D8-0x315388]. It does this when
///   its one-time switch gets r3 0 and the check that the switch calls
///   fails [OFW-4.93 lv1 a:0x30174C-0x301770]. The live 4.93 table holds
///   that function for 145 and 156 (see
///   [`LIVE_TABLE_HANDLERS`](cellgov_ps3_abi::lv1::table::LIVE_TABLE_HANDLERS)),
///   so no hypercall reaches the two handlers.
///
/// r3 gets [`DESTRUCT_LOGICAL_SPE_NO_ENTRY_R3`], with r4 to r10 cleared,
/// when r3 names an event receive port, an irq outlet, an address space,
/// the logical PPE or a released id. Each fails the handler's class step.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the SPE is not type 1, whose teardown no read gives;
/// - no source gives the SPE's irq outlets, or the hypervisor does not
///   hold one of them;
/// - no storage holds the status doubleword of an outlet's plug.
pub(crate) fn destruct(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    notifiers: &TransitionNotifierState,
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
    if spe.spe_type != LOGICAL_SPE_TYPE_1 {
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
    // [OFW-4.93 lv1 a:0x315DD0-0x315DE4] The type 1 teardown drops the
    // reference of the notifier's port at +144 and stores 0 there.
    if notifiers.notifiers().contains_key(&id) {
        answer.push_change(SpeChange::NotifierCleared(id));
    }
    answer.push_change(SpeChange::Destructed(id));
    answer.push_change(InterruptChange::IdReleased(id));
    match destruct_outlets(request, &call.outlets, state, &mut answer) {
        Ok(()) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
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
#[path = "tests/destruct_notifier_tests.rs"]
mod notifier_tests;

#[cfg(test)]
#[path = "tests/destruct_class_tests.rs"]
mod class_tests;
