//! Hypercall 66, `clear_spe_interrupt_status`.
//!
//! lv1's clear method changes nothing unless the SPE's doubleword at +184
//! holds [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]. An SPE leaves
//! construct without that bit. It holds the bit while it holds a physical
//! SPU: a type 0 SPE after `enable_logical_spe`, and a type 1 SPE while it
//! runs a request of `authenticate_program_segment`. See
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`] for lv1's steps.
//!
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_HANDLERS

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu_privilege_1::{
    INT_CLASS_TRANSLATION, INT_STAT_MFC_DATA_STORAGE, MFC_DSISR_OFFSET,
};
use cellgov_ps3_abi::lv1::call::CLEAR_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::{
    clear_spe_interrupt_status_handler, CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
    CLEAR_SPE_INTERRUPT_STATUS_CAUSE_MASK, CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3,
    CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3, SPE_CALL_BUSY_BITS, SPE_INTERRUPT_CLASS_MASKS,
    SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::physical_interrupt::{after_store, status_after_clear};
use super::segment_interrupt;
use super::shadow::{
    doubleword_write, physical_interrupt_status, physical_privilege_1, read_register, status_copy,
    NO_SHADOW_PAGE,
};
use super::{EnabledSpe, LogicalSpe, SpeChange, SpeInterruptClass, SpeState};
use crate::answer::{
    unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError,
};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::group::interrupt::pause::PausedThreadState;
use crate::group::interrupt::raise::RaiseState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CLEAR_SPE_INTERRUPT_STATUS,
    name: "clear_spe_interrupt_status",
    cost: None,
    handler: |request, input| {
        clear_status(
            request,
            input.firmware,
            &PlugState::of(input),
            input.groups.interrupt().paused(),
            input.groups.spe(),
        )
    },
}];

fn refuse(request: &HypercallRequest, what: &'static str) -> HypercallDisposition {
    HypercallDisposition::Refused(HypercallRefusal::UnmodelledInput {
        number: request.number,
        unit: request.unit,
        pc: request.pc,
        what: unmodelled(what),
    })
}

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 66 for the class r4 of the SPE r3, with r4 to r10 cleared.
///
/// The answers, in lv1's order:
/// - r4 is above 2: [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`]. lv1 does not
///   read r3 on this path.
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// - r3 names an SPE that holds no physical SPU: 0, and no state changes.
/// - r3 names an enabled type 0 SPE: 0. lv1 clears the bits of r5 that the
///   class defines in its interrupt status register of the physical SPU, and
///   then copies the register to the SPE's shadow page; see [`status_copy`]
///   for the fault registers that it copies too. When r4 is 1 and r5 holds
///   [`INT_STAT_MFC_DATA_STORAGE`], lv1 first stores r6 in `MFC_DSISR`; see
///   [`store_cause`]. When a status bit that the class's mask holds stays
///   set, the SPU sends another interrupt; see [`after_store`].
/// - r3 names a type 1 SPE that runs a segment request, and r4 is 2: 0. The
///   bits of r5 leave the kept status; see [`segment_interrupt::clear`],
///   which also gives the refusals of such an SPE.
///
/// The answer for an SPE that holds no physical SPU rests on two kinds of
/// clear bits in the SPE's doubleword at +184:
/// - [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: without it, lv1's method
///   returns 0 and changes nothing. A type 0 SPE gets the bit from
///   `enable_logical_spe`. A type 1 SPE gets it only from lv1's SPE
///   scheduler, after hypercall 99 or one of lv1's service requests
///   started the SPE. The hypervisor answers only hypercall 99 of those.
/// - the busy bits of lv1's lock helper, as for hypercall 54.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - no read gives the doubleword at +184 of an SPE of that type;
/// - the clear leaves a status bit whose mask bit is set, and
///   [`after_store`] is a refusal;
/// - the SPE runs a request whose steps the state does not hold;
/// - the memory holds no registers of the physical SPU. The memory of a kernel
///   run holds them for each SPU, also after lv1 takes the SPU back;
/// - CellGov holds no storage for the SPE's shadow page.
///
/// Facts: `hcall:clear_spe_interrupt_status`, `hcall:destruct_logical_spe`.
pub(crate) fn clear_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
    paused: &PausedThreadState,
    group: &SpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| clear_spe_interrupt_status_handler(fw).is_some())
    else {
        return refuse(
            request,
            "an SPE interrupt status clear at a firmware whose lv1 handler is not read",
        );
    };
    let class = usize::try_from(request.r(4));
    let Some(class) = class.ok().filter(|&class| class < SPE_IRQ_CLASSES) else {
        return status(CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3);
    };
    let table = ObjectTable {
        ports: state.ports,
        spes: state.spes,
        spaces: state.spaces,
    };
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => return status(CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3),
        None => {
            return refuse(
                request,
                "an SPE interrupt status clear whose spe id names no object CellGov holds",
            )
        }
    };
    if let Some(load) = group.segments().loads().get(&spe.id) {
        return segment_interrupt::clear(request, spe, load, state.storage);
    }
    let Some(flags) = group
        .enabled()
        .flags(firmware, spe)
        .filter(|flags| flags & SPE_CALL_BUSY_BITS == 0)
    else {
        return refuse(
            request,
            "an SPE interrupt status clear on an SPE whose type's +184 doubleword no read gives",
        );
    };
    if flags & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT == 0 {
        return status(zero_extended(LV1_SUCCESS));
    }
    let raise = RaiseState {
        bitmaps: state.bitmaps,
        ports: state.ports,
        paused,
        storage: state.storage,
    };
    match clear_physical_spu(request, firmware, &raise, spe, class, group) {
        Ok(answer) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
    }
}

const NO_REGISTERS: UnmodelledError = UnmodelledError::new(
    "an SPE interrupt status clear on an enabled SPE with unmodelled physical SPU registers",
);

/// Adds to `answer` lv1's stores of the bits of r6 that
/// [`CLEAR_SPE_INTERRUPT_STATUS_CAUSE_MASK`] holds: to the copy of
/// `MFC_DSISR` in the shadow page of `spe`, and then to the `MFC_DSISR` of
/// the physical SPU that `enabled` holds.
///
/// # Errors
///
/// Returns the refusal text when `storage` does not hold the shadow page or
/// the register.
///
/// Facts: `lv1.spe.clear_spe_interrupt_status_dsisr_order`.
fn store_cause(
    request: &HypercallRequest,
    storage: &GuestMemory,
    firmware: &str,
    (spe, enabled): (&LogicalSpe, &EnabledSpe),
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let cause = request.r(6) & CLEAR_SPE_INTERRUPT_STATUS_CAUSE_MASK;
    let store = |area: u64| doubleword_write(request, storage, area + MFC_DSISR_OFFSET, cause);
    let register = physical_privilege_1(firmware, enabled)
        .and_then(store)
        .ok_or(NO_REGISTERS)?;
    let copy = store(spe.shadow_real).ok_or(NO_SHADOW_PAGE)?;
    answer.effects.extend([copy, register]);
    Ok(())
}

/// The answer for the class `class` of the enabled type 0 SPE `spe`: lv1's
/// stores to the class's interrupt status register of the physical SPU
/// and to the SPE's shadow page. A clear of the data storage bit of class 1
/// first stores the cause; see [`store_cause`]. The SPU can then send another
/// interrupt packet of the class, and the answer carries it; see
/// [`after_store`].
///
/// # Errors
///
/// Returns the reason for each refusal of [`clear_status`] that an active
/// SPE causes.
///
/// Facts: `hcall:clear_spe_interrupt_status`,
/// `hw.spu.privilege_1.interrupt_after_store`.
fn clear_physical_spu(
    request: &HypercallRequest,
    firmware: &str,
    state: &RaiseState<'_>,
    spe: &LogicalSpe,
    class: usize,
    group: &SpeState,
) -> Result<HypercallAnswer, UnmodelledError> {
    let storage = state.storage;
    let enabled = group
        .enabled()
        .enabled()
        .get(&spe.id)
        .ok_or(UnmodelledError::new(
            "an SPE interrupt status clear on a running SPE that no enable call gave its physical SPU, whose clear method no read gives",
        ))?;
    let register = physical_interrupt_status(firmware, enabled, class).ok_or(NO_REGISTERS)?;
    let held = read_register(storage, register, 8).ok_or(NO_REGISTERS)?;
    let cleared = request.r(5) & SPE_INTERRUPT_CLASS_MASKS.get(class).ok_or(NO_REGISTERS)?;
    let clear = doubleword_write(request, storage, register, cleared).ok_or(NO_REGISTERS)?;
    let on_spu = (spe, enabled);
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if class == INT_CLASS_TRANSLATION && request.r(5) & INT_STAT_MFC_DATA_STORAGE != 0 {
        store_cause(request, storage, firmware, on_spu, &mut answer)?;
    }
    let effects = &answer.effects;
    let left = status_after_clear(storage, effects, firmware, enabled, class, held, cleared)
        .ok_or(NO_REGISTERS)?;
    answer.effects.push(clear);
    status_copy(
        request,
        storage,
        firmware,
        on_spu,
        (class, left),
        &mut answer,
    )?;
    answer.push_change(SpeChange::InterruptRearmed(SpeInterruptClass {
        spe: spe.id,
        class: class as u64,
    }));
    let mask = group.masks().masks().get(&(spe.id, class as u64));
    let mask = mask.map_or(0, |mask| mask.mask);
    after_store(
        request,
        firmware,
        state,
        on_spu,
        (class, left, mask),
        &mut answer,
    )?;
    Ok(answer)
}

#[cfg(test)]
#[path = "tests/clear_status_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/clear_status_class_tests.rs"]
mod class_tests;

#[cfg(test)]
#[path = "tests/clear_status_type_0_tests.rs"]
mod type_0_tests;

#[cfg(test)]
#[path = "tests/clear_status_cause_tests.rs"]
mod cause_tests;
