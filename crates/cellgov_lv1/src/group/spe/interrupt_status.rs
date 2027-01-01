//! Hypercall 67, `get_spe_interrupt_status`: the call gives the interrupt
//! status of one interrupt class of a logical SPE.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::GET_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::interrupt_status::spe_interrupt_status_handler;
use cellgov_ps3_abi::lv1::spe::{
    CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT, SPE_CALL_BUSY_BITS, SPE_INTERRUPT_CLASS_MASKS,
    SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::segment_interrupt;
use super::shadow::{physical_interrupt_status, read_register, status_copy};
use super::{LogicalSpe, SpeState};
use crate::answer::{
    unmodelled, HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError,
};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: GET_SPE_INTERRUPT_STATUS,
    name: "get_spe_interrupt_status",
    cost: None,
    handler: |request, input| {
        interrupt_status(request, input.firmware, input.storage, input.groups.spe())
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

/// Hypercall 67: the interrupt status of the class r4 of the SPE r3 in r4,
/// with r5 to r10 cleared.
///
/// The answers, each with r3 = 0:
/// - For an SPE that holds no physical SPU, r4 gets 0, and no state changes.
///   Without [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`], lv1's method gives
///   the status 0 and reads no register.
/// - For a type 1 SPE that runs a request, r4 gets the status that lv1 keeps
///   for the class; see [`segment_interrupt::status`], which also gives the
///   refusals of such an SPE.
/// - For an enabled type 0 SPE, r4 gets the class's interrupt status
///   register of the physical SPU, ANDed with the class's entry of
///   [`SPE_INTERRUPT_CLASS_MASKS`]. lv1 copies the register, before the
///   AND, to the SPE's shadow page; see [`status_copy`] for the fault
///   registers that it copies too.
///
/// When the call fails, lv1 returns one of these statuses in r3:
/// - 0x0000_0002_FFFF_FFEF for a class above 2
///   [OFW-4.93 lv1 a:0x2FEB34-0x2FEB44];
/// - 0x0000_0001_FFFF_FFFA for an id that names no SPE
///   [OFW-4.93 lv1 a:0x2FEACC-0x2FEAD8].
///
/// On a failure, r4 is the doubleword that earlier code on that thread
/// left in a slot of lv1's stack. CellGov does not hold lv1's stack.
///
/// The call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r4 is above 2, for which lv1's call fails;
/// - r3 names no SPE that the hypervisor holds;
/// - no read gives the doubleword at +184 of an SPE of that type;
/// - the SPE runs a request whose steps the state does not hold;
/// - `storage` holds no registers of the physical SPU. The memory of a kernel
///   run holds them for each SPU, also after lv1 takes the SPU back;
/// - CellGov holds no storage for the shadow page of an enabled SPE.
///
/// Facts: `hcall:get_spe_interrupt_status`.
fn interrupt_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    storage: &GuestMemory,
    group: &SpeState,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_interrupt_status_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE interrupt status call at a firmware whose lv1 handler is not read",
        );
    };
    let class = usize::try_from(request.r(4));
    let Some(class) = class.ok().filter(|&class| class < SPE_IRQ_CLASSES) else {
        return refuse(
            request,
            "an SPE interrupt status call for a class above 2, whose r4 lv1 leaves as a stack value",
        );
    };
    let Some(spe) = group.spes().spe(request.r(3)) else {
        return refuse(
            request,
            "an SPE interrupt status call on an spe id that names no SPE CellGov holds",
        );
    };
    if let Some(load) = group.segments().loads().get(&spe.id) {
        return segment_interrupt::status(request, load);
    }
    let Some(flags) = group
        .enabled()
        .flags(firmware, spe)
        .filter(|flags| flags & SPE_CALL_BUSY_BITS == 0)
    else {
        return refuse(
            request,
            "an SPE interrupt status call on an SPE whose type's +184 doubleword no read gives",
        );
    };
    if flags & CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT == 0 {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            zero_extended(LV1_SUCCESS),
            [0],
        ));
    }
    match physical_status(request, firmware, storage, spe, class, group) {
        Ok(answer) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
    }
}

/// The answer for the class `class` of the SPE `spe`, whose doubleword at
/// +184 has [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]: the masked status in
/// r4, and lv1's copy of the unmasked status to the SPE's shadow page.
///
/// # Errors
///
/// Returns the reason for each refusal of [`interrupt_status`] that an
/// active SPE causes.
///
/// Facts: `hcall:get_spe_interrupt_status`.
fn physical_status(
    request: &HypercallRequest,
    firmware: &str,
    storage: &GuestMemory,
    spe: &LogicalSpe,
    class: usize,
    group: &SpeState,
) -> Result<HypercallAnswer, UnmodelledError> {
    const NO_REGISTERS: UnmodelledError = UnmodelledError::new(
        "an SPE interrupt status call on an enabled SPE with unmodelled physical SPU registers",
    );
    let enabled = group
        .enabled()
        .enabled()
        .get(&spe.id)
        .ok_or(UnmodelledError::new(
            "an SPE interrupt status call on a running SPE that no enable call gave its physical SPU, whose status method no read gives",
        ))?;
    let register = physical_interrupt_status(firmware, enabled, class).ok_or(NO_REGISTERS)?;
    let held = read_register(storage, register, 8).ok_or(NO_REGISTERS)?;
    let mask = SPE_INTERRUPT_CLASS_MASKS.get(class).ok_or(NO_REGISTERS)?;
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), [held & mask]);
    status_copy(
        request,
        storage,
        firmware,
        (spe, enabled),
        (class, held),
        &mut answer,
    )?;
    Ok(answer)
}

#[cfg(test)]
#[path = "tests/interrupt_status_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/interrupt_status_type_0_tests.rs"]
mod type_0_tests;
