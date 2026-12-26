//! Hypercall 61, `set_spe_interrupt_mask`, and the interrupt mask that the
//! hypervisor keeps for each class of each logical SPE.
//!
//! lv1 keeps the mask at +112 of the interrupt object of the class's irq
//! outlet; see [`cellgov_ps3_abi::lv1::spe`]. For an enabled SPE, the
//! class's interrupt mask register of the physical SPU holds the same
//! mask.
//!
//! Facts: `topic:lv1.spe.interrupt_object_of_a_type_0_spe`.

use std::collections::BTreeMap;

use cellgov_mem::lanes::{self, LaneValue, ObjectLanes};
use cellgov_ps3_abi::lv1::call::SET_SPE_INTERRUPT_MASK;
use cellgov_ps3_abi::lv1::spe::{
    spe_interrupt_mask_handler, LOGICAL_SPE_TYPE_0, LOGICAL_SPE_TYPE_1,
    SET_SPE_INTERRUPT_MASK_CLASS_R3, SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3, SPE_INTERRUPT_CLASS_MASKS,
};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::authenticate::unless_running;
use super::physical_interrupt::{after_mask_store, outlet};
use super::shadow::{physical_interrupt_status, read_register};
use super::{EnabledSpe, LogicalSpe, SpeChange, SpeState, LOGICAL_SPE_INTERRUPT_MASK_SOURCE};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::group::interrupt::object_table::{HeldObject, ObjectTable};
use crate::group::interrupt::raise::RaiseState;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: SET_SPE_INTERRUPT_MASK,
    name: "set_spe_interrupt_mask",
    cost: None,
    handler: |request, input| {
        let table = ObjectTable {
            ports: input.groups.interrupt().ports(),
            spes: input.groups.spe().spes(),
            spaces: input.groups.memory().spaces(),
        };
        let interrupt = input.groups.interrupt();
        let raise = RaiseState {
            bitmaps: interrupt.bitmaps(),
            ports: interrupt.ports(),
            paused: interrupt.paused(),
            storage: input.storage,
        };
        let kept = set_interrupt_mask(request, input.firmware, &table);
        unless_running(
            request,
            input.groups.spe(),
            on_physical_spu(request, input.firmware, input.groups.spe(), &raise, kept),
            "an SPE interrupt mask call on an SPE that runs a request, whose physical SPU CellGov does not hold",
        )
    },
}];

/// `kept`, the answer of [`set_interrupt_mask`], with the interrupt that the
/// physical SPU of an enabled type 0 SPE sends for the new mask.
///
/// The SPU sends an interrupt for a mask bit whose status bit is already
/// set [CBEA p:273 s:21.7]. The answer stays unchanged in these cases:
/// - the call failed;
/// - the SPE holds no physical SPU;
/// - the mask shares no bit with the status of the class.
///
/// The call is a refusal in these cases:
/// - the mask is not 0, and `state` does not hold the status register;
/// - the mask shares a bit with the status, and the outlet of the class
///   has a pending event. An earlier mask then sent an interrupt, and the
///   hypervisor does not keep whether the SPU can send another;
/// - [`after_mask_store`] is a refusal.
///
/// Facts: `lv1.spe.interrupt_object_of_a_type_0_spe.5`,
/// `topic:lv1.spe.type_0_interrupts`.
fn on_physical_spu(
    request: &HypercallRequest,
    firmware: Option<&str>,
    group: &SpeState,
    state: &RaiseState<'_>,
    kept: HypercallDisposition,
) -> HypercallDisposition {
    let HypercallDisposition::Answered(mut answer) = kept else {
        return kept;
    };
    let enabled = group.enabled().enabled().get(&request.r(3));
    let held = firmware.zip(enabled.zip(group.spes().spe(request.r(3))));
    if let Some((firmware, (enabled, spe))) =
        held.filter(|_| answer.r3 == zero_extended(LV1_SUCCESS))
    {
        let sent = store_mask(request, firmware, state, enabled, spe, &mut answer);
        if let Err(error) = sent {
            return error.refusal(request);
        }
    }
    HypercallDisposition::Answered(answer)
}

/// Adds to `answer` the interrupt that follows lv1's store of the mask r5 in
/// the mask register of the class r4 of the physical SPU that `enabled`
/// holds.
///
/// # Errors
///
/// Returns the reason for each refusal of [`on_physical_spu`].
fn store_mask(
    request: &HypercallRequest,
    firmware: &str,
    state: &RaiseState<'_>,
    enabled: &EnabledSpe,
    spe: &LogicalSpe,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let class = request.r(4) as usize;
    let mask = request.r(5) & SPE_INTERRUPT_CLASS_MASKS.get(class).copied().unwrap_or(0);
    if mask == 0 {
        return Ok(());
    }
    let status = physical_interrupt_status(firmware, enabled, class)
        .and_then(|register| read_register(state.storage, register, 8))
        .ok_or(UnmodelledError::new(
            "an SPE interrupt mask call on an enabled SPE whose physical SPU's status register CellGov does not hold",
        ))?;
    let pending = outlet(firmware, spe, class).is_some_and(|id| state.ports.is_pending(id));
    if status & mask != 0 && pending {
        return Err(UnmodelledError::new(
            "an SPE interrupt mask call with a set status bit while the irq outlet has a pending event, so it is not known whether the SPU sends another interrupt",
        ));
    }
    after_mask_store(
        request,
        firmware,
        state,
        (spe, class),
        (status, mask),
        answer,
    )
}

/// The interrupt mask of one interrupt class of one logical SPE.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InterruptMask {
    /// The spe id.
    pub spe: u64,
    /// The interrupt class, 0 to 2.
    pub class: u64,
    /// The mask, which lv1 keeps at +112 of the class's interrupt object.
    pub mask: u64,
}

/// Fields 1 to 3: the spe id, the class and the mask.
impl LaneValue for InterruptMask {
    fn lanes(&self, lanes: &mut ObjectLanes) {
        lanes.lane(1, 0, self.spe);
        lanes.lane(2, 0, self.class);
        lanes.lane(3, 0, self.mask);
    }
}

/// The interrupt mask of each class of each logical SPE, by spe id and
/// class.
///
/// A class with no entry has the mask 0, as the interrupt object's
/// constructor leaves it. A mask of 0 removes the entry, so the state is
/// the same for a class that got the mask 0 and a class that got no mask.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InterruptMaskState {
    masks: BTreeMap<(u64, u64), InterruptMask>,
}

impl InterruptMaskState {
    /// Each mask that is not 0, by its spe id and class.
    pub fn masks(&self) -> &BTreeMap<(u64, u64), InterruptMask> {
        &self.masks
    }

    /// Keeps `mask` in place of the mask of its SPE and class.
    pub(crate) fn set(&mut self, mask: InterruptMask) {
        if mask.mask == 0 {
            self.masks.remove(&(mask.spe, mask.class));
        } else {
            self.masks.insert((mask.spe, mask.class), mask);
        }
    }

    /// Removes the mask of each class of the SPE with the spe id `spe`,
    /// which a destruct call destroyed.
    pub(crate) fn remove_spe(&mut self, spe: u64) {
        self.masks.retain(|&(id, _), _| id != spe);
    }

    /// The sync-state terms of the masks.
    ///
    /// Each mask is one object of the lane source
    /// `LOGICAL_SPE_INTERRUPT_MASK_SOURCE`, keyed by its index in spe id
    /// and class order. A state with no mask adds no term.
    pub fn sync_term(&self) -> u128 {
        (0u64..)
            .zip(self.masks.values())
            .fold(0u128, |sum, (index, mask)| {
                sum.wrapping_add(lanes::value_term(
                    LOGICAL_SPE_INTERRUPT_MASK_SOURCE,
                    index,
                    mask,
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

/// Hypercall 61: the class r4 of the SPE r3 keeps the mask r5, with r4 to
/// r10 cleared.
///
/// The answers:
/// - r4 is above 2: [`SET_SPE_INTERRUPT_MASK_CLASS_R3`], and no mask
///   changes. lv1 does not read r3 or r5 on this path.
/// - r3 names a port, an irq outlet, an address space, the logical PPE or
///   a released id: [`SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3`], and no mask
///   changes. Each fails the worker's class step.
/// - otherwise: success, and the class keeps r5 AND the class's entry of
///   [`SPE_INTERRUPT_CLASS_MASKS`].
///
/// No type 0 or type 1 SPE that the hypervisor holds has a busy bit at
/// +184, so lv1's call function calls the mask method.
///
/// - **Type 1:** the method stores the mask and returns 0 for an SPE with
///   no physical SPU. For an SPE that runs a request, it first checks the
///   SPU, and the caller refuses the call.
/// - **Type 0:** the method returns 0 for each SPE. For an enabled SPE, it
///   also stores the mask in the physical SPU's register.
///
/// The answer holds only the mask. For an enabled SPE, [`on_physical_spu`]
/// adds the interrupt that the physical SPU sends.
///
/// The partition's object table holds objects that the hypervisor does
/// not keep. So the call is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - r3 names no object that CellGov holds;
/// - the SPE has a type other than 0 and 1, whose interrupt objects no
///   read gives.
pub(crate) fn set_interrupt_mask(
    request: &HypercallRequest,
    firmware: Option<&str>,
    table: &ObjectTable<'_>,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| spe_interrupt_mask_handler(fw).is_some()) else {
        return refuse(
            request,
            "an SPE interrupt mask call at a firmware whose lv1 handler is not read",
        );
    };
    let class = request.r(4);
    let Some(&class_mask) = usize::try_from(class)
        .ok()
        .and_then(|index| SPE_INTERRUPT_CLASS_MASKS.get(index))
    else {
        return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            SET_SPE_INTERRUPT_MASK_CLASS_R3,
            [],
        ));
    };
    let spe = match table.held(firmware, request.r(3)) {
        Some(HeldObject::Spe(spe)) => spe,
        Some(_) => {
            return HypercallDisposition::Answered(HypercallAnswer::lv1_status(
                SET_SPE_INTERRUPT_MASK_NO_ENTRY_R3,
                [],
            ))
        }
        None => {
            return refuse(
                request,
                "an SPE interrupt mask call whose spe id names no object CellGov holds",
            )
        }
    };
    if !matches!(spe.spe_type, LOGICAL_SPE_TYPE_0 | LOGICAL_SPE_TYPE_1) {
        return refuse(
            request,
            "an SPE interrupt mask call on an SPE whose type's interrupt objects no read gives",
        );
    }
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(SpeChange::InterruptMaskSet(InterruptMask {
        spe: spe.id,
        class,
        mask: request.r(5) & class_mask,
    }));
    HypercallDisposition::Answered(answer)
}

#[cfg(test)]
#[path = "tests/interrupt_mask_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_hash_tests.rs"]
mod hash_tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_boot_tests.rs"]
mod boot_tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_class_tests.rs"]
mod class_tests;

#[cfg(test)]
#[path = "tests/interrupt_mask_type_0_tests.rs"]
mod type_0_tests;
