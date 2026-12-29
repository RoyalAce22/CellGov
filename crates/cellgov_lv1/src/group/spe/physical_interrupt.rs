//! The interrupt that the physical SPU of an enabled type 0 SPE sends after
//! a hypercall stores to the interrupt mask or status register of a class.
//! The SPU sends it when the two registers then have a set bit in common, and
//! it sent no packet of the class since the last store to the status register.
//!
//! lv1 takes the interrupt in these steps:
//! 1. It copies the status of the class to the SPE's shadow page.
//! 2. It gives an event to the class's irq outlet; see [`raise::event`].
//!
//! The answer of the call that makes the store carries both steps. CellGov
//! chose this time. On the console, hardware thread 0 takes the interrupt
//! after the call releases the SPE's lock, and no source gives the delay.
//!
//! The module also gives these answers:
//! - the status bits that stay set after a store to a status register;
//! - the event that an end of interrupt gives the class's irq outlet again.
//!
//! Facts: `topic:lv1.spe.type_0_interrupts`.

use cellgov_effects::Effect;
use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{SPU_IN_MBOX_DEPTH, SPU_MBOX_STAT_OFFSET};
use cellgov_ps3_abi::hw::spu_privilege_1::{
    INT_CLASS_TRANSLATION, INT_STAT_MFC_DATA_STORAGE, MFC_DSISR_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::{
    game_os_spe_by_id, LOGICAL_SPE_PROBLEM_OFFSET, LOGICAL_SPE_TYPE_0,
};
use cellgov_ps3_abi::lv2::spu::raw_spu;

use super::shadow::{
    fault_register, physical_area, physical_interrupt_status, physical_privilege_1, read_register,
    status_copy,
};
use super::{EnabledSpe, LogicalSpe, SpeChange, SpeInterruptClass, SpeState};
use crate::answer::{HypercallAnswer, UnmodelledError};
use crate::group::interrupt::raise::{self, RaiseState};
use crate::request::HypercallRequest;

/// The class of the SPU's application interrupts.
const APPLICATION: usize = raw_spu::CLASS_APPLICATION as usize;

/// The irq outlet of `class` of the SPE `spe`, or `None` when no source
/// gives its id at `firmware`.
fn outlet(firmware: &str, spe: &LogicalSpe, class: usize) -> Option<u64> {
    game_os_spe_by_id(firmware, spe.id)?
        .outlets
        .get(class)
        .copied()
}

/// The interrupt status of `class` that stays in the register of the
/// physical SPU after a store of `cleared`. The register holds `held`
/// before the store.
///
/// The status holds each of these bits while its condition holds, even after
/// a store that clears the bit:
/// - the mailbox bit, while the outbound interrupt mailbox holds a message;
/// - the mailbox threshold bit, while the inbound mailbox is empty;
/// - the data storage bit, while `MFC_DSISR` is not 0.
///
/// `effects` holds the stores that lv1 made earlier in the same call. A
/// store to `MFC_DSISR` there gives the word of that register.
///
/// The status is `None` in these cases, for the register of a condition:
/// - no source gives its address at `firmware`;
/// - `storage` does not hold it, and `effects` does not give its word.
///
/// Facts: `hw.spu.privilege_1.data_storage_status`,
/// `hw.spu.privilege_1.idle_class_2`.
pub(super) fn status_after_clear(
    storage: &GuestMemory,
    effects: &[Effect],
    firmware: &str,
    enabled: &EnabledSpe,
    class: usize,
    held: u64,
    cleared: u64,
) -> Option<u64> {
    let level = |bit: u64, holds: bool| if holds { bit } else { 0 };
    let levels = match class {
        INT_CLASS_TRANSLATION => {
            let at = physical_privilege_1(firmware, enabled)? + MFC_DSISR_OFFSET;
            let cause = fault_register(storage, effects, at)?;
            level(INT_STAT_MFC_DATA_STORAGE, cause != 0)
        }
        APPLICATION => {
            let area = physical_area(firmware, enabled)?;
            let at = area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_MBOX_STAT_OFFSET);
            let counts = read_register(storage, at, 4)?;
            // [CBEA p:100 s:8.6.3] SPU_Mbox_Stat holds the outbound interrupt messages in bits 8:15, and the free inbound entries in bits 16:23.
            let [_, messages, free, _] = (counts as u32).to_be_bytes();
            // [CBEA p:268 s:21.5.3] The bit is set whenever the outbound interrupt mailbox holds a message.
            // [CBEA p:269 s:21.5.3] The empty inbound mailbox sets the threshold bit again after a clear.
            level(raw_spu::INT_STAT_MAILBOX, messages != 0)
                | level(
                    raw_spu::INT_STAT_MAILBOX_THRESHOLD,
                    u32::from(free) == SPU_IN_MBOX_DEPTH,
                )
        }
        _ => 0,
    };
    Some(held & !cleared | levels)
}

/// Adds to `answer` the interrupt that `enabled`, the physical SPU of `spe`,
/// sends after lv1's store to the mask or status register of `class`. After
/// the store, the registers hold `mask` and `status`. A mask that shares no
/// bit with the status sends none.
///
/// The caller makes sure that the SPU sent no interrupt packet for the class
/// since the last store to the status register; see
/// [`SentInterruptState`](super::SentInterruptState). The answer keeps that
/// the SPU then sent one.
///
/// # Errors
///
/// Returns the refusal text in these cases:
/// - no source gives the outlet of the class;
/// - [`status_copy`] refuses the copy to the shadow page;
/// - [`raise::event`] refuses the event.
///
/// Facts: `hw.spu.privilege_1.interrupt_after_store`,
/// `topic:lv1.spe.type_0_interrupts`.
pub(super) fn after_store(
    request: &HypercallRequest,
    firmware: &str,
    state: &RaiseState<'_>,
    (spe, enabled): (&LogicalSpe, &EnabledSpe),
    (class, status, mask): (usize, u64, u64),
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    if status & mask == 0 {
        return Ok(());
    }
    let outlet = outlet(firmware, spe, class).ok_or(UnmodelledError::new(
        "an SPE interrupt on an irq outlet whose id no source gives",
    ))?;
    status_copy(
        request,
        state.storage,
        firmware,
        (spe, enabled),
        (class, status),
        answer,
    )?;
    answer.push_change(SpeChange::InterruptSent(SpeInterruptClass {
        spe: spe.id,
        class: class as u64,
    }));
    raise::event(request.into(), state, outlet, answer)
}

/// Whether the node of the irq outlet `id` gives the outlet another event at
/// an end of interrupt, or `None` when `id` is not an outlet of a type 0 SPE.
///
/// lv1 gives the event while the SPE holds a physical SPU and the status
/// register of the class holds a bit of the class's mask. It makes no copy
/// to the shadow page, and the SPU sends no packet.
///
/// # Errors
///
/// Returns the refusal text when the SPE holds a physical SPU, the mask is
/// not 0, and `storage` does not hold the status register.
///
/// Facts: `lv1.spe.type_0_interrupts.end_of_interrupt`.
pub(crate) fn type_0_spe_node_raise(
    group: &SpeState,
    firmware: &str,
    storage: &GuestMemory,
    id: u64,
) -> Option<Result<bool, &'static str>> {
    let mut type_0 = group
        .spes()
        .spes()
        .values()
        .filter(|spe| spe.spe_type == LOGICAL_SPE_TYPE_0);
    let (spe, class) = type_0.find_map(|spe| {
        let outlets = game_os_spe_by_id(firmware, spe.id)?.outlets;
        Some((spe, outlets.iter().position(|&outlet| outlet == id)?))
    })?;
    let mask = group.masks().masks().get(&(spe.id, class as u64));
    let (Some(enabled), Some(mask)) = (group.enabled().enabled().get(&spe.id), mask) else {
        return Some(Ok(false));
    };
    let status = physical_interrupt_status(firmware, enabled, class)
        .and_then(|register| read_register(storage, register, 8));
    Some(status.map(|status| status & mask.mask != 0).ok_or(
        "an end of interrupt on an irq outlet of an enabled SPE whose physical SPU's status register CellGov does not hold",
    ))
}

#[cfg(test)]
#[path = "tests/physical_interrupt_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/physical_interrupt_end_tests.rs"]
mod end_tests;
