//! The interrupt that the physical SPU of an enabled type 0 SPE sends when
//! a hypercall stores a mask that holds a set status bit of the class.
//!
//! lv1 takes the interrupt in these steps:
//! 1. It copies the status of the class to the SPE's shadow page.
//! 2. It gives an event to the class's irq outlet; see [`raise::event`].
//!
//! The answer of the call that stores the mask carries both steps. CellGov
//! chose this time. On the console, hardware thread 0 takes the interrupt
//! after the call releases the SPE's lock, and no source gives the delay.
//!
//! The module also gives the status bits that stay set after a store to a
//! status register.
//!
//! Facts: `topic:lv1.spe.type_0_interrupts`.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::hw::spu::{SPU_IN_MBOX_DEPTH, SPU_MBOX_STAT_OFFSET};
use cellgov_ps3_abi::hw::spu_privilege_1::{
    INT_CLASS_TRANSLATION, INT_STAT_MFC_DATA_STORAGE, MFC_DSISR_OFFSET,
};
use cellgov_ps3_abi::lv1::spe::{game_os_spe_by_id, LOGICAL_SPE_PROBLEM_OFFSET};
use cellgov_ps3_abi::lv2::spu::raw_spu;

use super::shadow::{physical_area, physical_privilege_1, read_register, status_copy};
use super::{EnabledSpe, LogicalSpe};
use crate::answer::{HypercallAnswer, UnmodelledError};
use crate::group::interrupt::raise::{self, RaiseState};
use crate::request::HypercallRequest;

/// The class of the SPU's application interrupts.
const APPLICATION: usize = raw_spu::CLASS_APPLICATION as usize;

/// The irq outlet of `class` of the SPE `spe`, or `None` when no source
/// gives its id at `firmware`.
pub(super) fn outlet(firmware: &str, spe: &LogicalSpe, class: usize) -> Option<u64> {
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
/// - the mailbox threshold bit, while the inbound mailbox is empty;
/// - the data storage bit, while `MFC_DSISR` is not 0.
///
/// The status is `None` in these cases, for the register of a condition:
/// - no source gives its address at `firmware`;
/// - `storage` does not hold it.
///
/// Facts: `hw.spu.privilege_1.data_storage_status`,
/// `hw.spu.privilege_1.idle_class_2`.
pub(super) fn status_after_clear(
    storage: &GuestMemory,
    firmware: &str,
    enabled: &EnabledSpe,
    class: usize,
    held: u64,
    cleared: u64,
) -> Option<u64> {
    let left = held & !cleared;
    let (bit, holds) = match class {
        INT_CLASS_TRANSLATION => {
            let at = physical_privilege_1(firmware, enabled)? + MFC_DSISR_OFFSET;
            let cause = read_register(storage, at, 8)?;
            (INT_STAT_MFC_DATA_STORAGE, cause != 0)
        }
        APPLICATION => {
            let area = physical_area(firmware, enabled)?;
            let at = area + LOGICAL_SPE_PROBLEM_OFFSET + u64::from(SPU_MBOX_STAT_OFFSET);
            // [CBEA p:100 s:8.6.3] SPU_Mbox_Stat holds the free inbound entries in bits 16:23.
            let free = read_register(storage, at, 4)? >> 8 & 0xFF;
            // [CBEA p:269 s:21.5.3] The empty mailbox sets the bit again after a clear.
            let empty = free == u64::from(SPU_IN_MBOX_DEPTH);
            (raw_spu::INT_STAT_MAILBOX_THRESHOLD, empty)
        }
        _ => return Some(left),
    };
    Some(if holds { left | bit } else { left })
}

/// Adds to `answer` the interrupt that the physical SPU of `spe` sends when
/// lv1 stores `mask` in the mask register of `class`, whose status register
/// holds `status`. A mask that shares no bit with the status sends none.
///
/// The caller makes sure that the SPU sent no interrupt packet for the class
/// since the last store to the status register. The SPU sends only one such
/// packet between two stores to that register.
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
pub(super) fn after_mask_store(
    request: &HypercallRequest,
    firmware: &str,
    state: &RaiseState<'_>,
    (spe, class): (&LogicalSpe, usize),
    (status, mask): (u64, u64),
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    if status & mask == 0 {
        return Ok(());
    }
    let outlet = outlet(firmware, spe, class).ok_or(UnmodelledError::new(
        "an SPE interrupt on an irq outlet whose id no source gives",
    ))?;
    let copy = status_copy(request, state.storage, spe, class, status)?;
    answer.effects.push(copy);
    raise::event(request.into(), state, outlet, answer)
}

#[cfg(test)]
#[path = "tests/physical_interrupt_tests.rs"]
mod tests;
