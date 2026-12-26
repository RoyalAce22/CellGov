//! Hypercall 66, `clear_spe_interrupt_status`.
//!
//! lv1's clear method changes nothing unless the SPE's doubleword at +184
//! holds [`CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT`]. An SPE leaves
//! construct without that bit, and `enable_logical_spe` sets it. See
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`] for lv1's steps.
//!
//! [`CLEAR_SPE_INTERRUPT_STATUS_HANDLERS`]: cellgov_ps3_abi::lv1::spe::CLEAR_SPE_INTERRUPT_STATUS_HANDLERS

use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::spu::{SPU_IN_MBOX_DEPTH, SPU_MBOX_STAT_OFFSET};
use cellgov_ps3_abi::hw::spu_privilege_1::{INT_STAT_MFC_ERROR, INT_STAT_OFFSETS};
use cellgov_ps3_abi::lv1::call::CLEAR_SPE_INTERRUPT_STATUS;
use cellgov_ps3_abi::lv1::spe::{
    clear_spe_interrupt_status_handler, CLEAR_SPE_INTERRUPT_STATUS_ACTIVE_BIT,
    CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3, CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3,
    LOGICAL_SPE_PROBLEM_OFFSET, SPE_CALL_BUSY_BITS, SPE_INTERRUPT_CLASS_MASKS, SPE_IRQ_CLASSES,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::spu::raw_spu;

use super::shadow::{doubleword_write, physical_area, physical_privilege_1};
use super::{LogicalSpe, SpeState};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::request::HypercallRequest;

/// The class of the MFC's translation interrupts.
const TRANSLATION: usize = 1;

/// The class of the SPU's application interrupts.
const APPLICATION: usize = raw_spu::CLASS_APPLICATION as usize;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: CLEAR_SPE_INTERRUPT_STATUS,
    name: "clear_spe_interrupt_status",
    cost: None,
    handler: |request, input| {
        let running = super::segment_interrupt::clear;
        if let Some(answer) = running(request, input.groups.spe(), input.storage) {
            return answer;
        }
        clear_status(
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

fn status(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 66 for the class r4 of the SPE r3, with r4 to r10 cleared.
///
/// The handler first gives the call to [`super::segment_interrupt::clear`],
/// which answers an SPE that runs a segment request and clears bits of its
/// status.
///
/// The answers, in lv1's order:
/// - r4 is above 2: [`CLEAR_SPE_INTERRUPT_STATUS_CLASS_R3`]. lv1 does not
///   read r3 on this path.
/// - r3 names an event receive port, an irq outlet, an address space, the
///   logical PPE or a released id: [`CLEAR_SPE_INTERRUPT_STATUS_NO_ENTRY_R3`].
/// - r3 names an SPE that the hypervisor holds and that no call enabled:
///   0, and no state changes.
/// - r3 names an enabled type 0 SPE, and r4 is 0 or 2: 0. lv1 clears the
///   bits of r5 that the class defines in its interrupt status register of the
///   physical SPU, and then copies the register to the SPE's shadow page.
///
/// The answer for an SPE that no call enabled rests on two kinds of clear
/// bits in the SPE's doubleword at +184:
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
/// - r3 names an enabled SPE and r4 is 1. lv1 then copies `MFC_DAR` and
///   `MFC_DSIPR` to the shadow page, and no source gives their words;
/// - the clear leaves an MFC error bit of class 0, for which lv1 copies
///   `MFC_CER`;
/// - the clear leaves a status bit whose mask bit is set, for which the
///   SPU sends an interrupt;
/// - CellGov does not hold the registers of the physical SPU, for example
///   after lv1 took the SPU back from an earlier SPE;
/// - CellGov holds no storage for the SPE's shadow page.
///
/// Facts: `hcall:clear_spe_interrupt_status`, `hcall:destruct_logical_spe`.
pub(crate) fn clear_status(
    request: &HypercallRequest,
    firmware: Option<&str>,
    state: &PlugState<'_>,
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
    match clear_physical_spu(request, firmware, state.storage, spe, class, group) {
        Ok(answer) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
    }
}

/// The answer for the class `class` of the enabled type 0 SPE `spe`: lv1's
/// stores to the class's interrupt status register of the physical SPU
/// and to the SPE's shadow page.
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
    storage: &GuestMemory,
    spe: &LogicalSpe,
    class: usize,
    group: &SpeState,
) -> Result<HypercallAnswer, UnmodelledError> {
    const NO_REGISTERS: UnmodelledError = UnmodelledError::new(
        "an SPE interrupt status clear on an enabled SPE whose physical SPU's registers CellGov does not hold",
    );
    if class == TRANSLATION {
        return Err(UnmodelledError::new(
            "an SPE interrupt status clear of class 1 on an enabled SPE, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ));
    }
    let enabled = group.enabled().enabled().get(&spe.id).ok_or(NO_REGISTERS)?;
    let privilege_1 = physical_privilege_1(firmware, enabled).ok_or(NO_REGISTERS)?;
    let offset = *INT_STAT_OFFSETS.get(class).ok_or(NO_REGISTERS)?;
    let register = privilege_1 + offset;
    let held = read_register(storage, register, 8).ok_or(NO_REGISTERS)?;
    let cleared = request.r(5) & SPE_INTERRUPT_CLASS_MASKS.get(class).ok_or(NO_REGISTERS)?;
    let mut left = held & !cleared;
    if class == APPLICATION {
        let area = physical_area(firmware, enabled).ok_or(NO_REGISTERS)?;
        let at = area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_MBOX_STAT_OFFSET);
        // [CBEA p:100 s:8.6.3] SPU_Mbox_Stat holds the free inbound entries in bits 16:23.
        let free = read_register(storage, at, 4).ok_or(NO_REGISTERS)? >> 8 & 0xFF;
        // [CBEA p:269 s:21.5.3] The empty mailbox sets the bit again after a clear.
        if free == u64::from(SPU_IN_MBOX_DEPTH) {
            left |= raw_spu::INT_STAT_MAILBOX_THRESHOLD;
        }
    } else if left & INT_STAT_MFC_ERROR != 0 {
        return Err(UnmodelledError::new(
            "an SPE interrupt status clear that leaves an MFC error of class 0, for which lv1 copies MFC_CER, whose word no source gives",
        ));
    }
    let mask = group.masks().masks().get(&(spe.id, class as u64));
    if mask.is_some_and(|mask| mask.mask & left != 0) {
        return Err(UnmodelledError::new(
            "an SPE interrupt status clear that leaves a status bit whose mask bit is set, for which the SPU sends an interrupt that CellGov does not send",
        ));
    }
    let shadow = doubleword_write(request, storage, spe.shadow_real + offset, left)
        .ok_or(UnmodelledError::new(
        "an SPE interrupt status clear on an SPE whose shadow page CellGov holds no storage for",
    ))?;
    let clear = doubleword_write(request, storage, register, cleared).ok_or(NO_REGISTERS)?;
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects.extend([clear, shadow]);
    Ok(answer)
}

/// The register of `len` bytes at the real address `at`, or `None` when
/// `storage` does not hold it.
fn read_register(storage: &GuestMemory, at: u64, len: u64) -> Option<u64> {
    let bytes = storage.read(ByteRange::new(GuestAddr::new(at), len)?)?;
    Some(
        bytes
            .iter()
            .fold(0, |word, &byte| word << 8 | u64::from(byte)),
    )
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
