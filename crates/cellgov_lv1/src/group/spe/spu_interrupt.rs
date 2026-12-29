//! The interrupt that a physical SPU sends for a status bit that its mask
//! holds, and lv1's answer for the type 0 SPE that holds the SPU.
//!
//! lv1 takes the interrupt in these steps:
//! 1. It copies the status of the class to the SPE's shadow page.
//! 2. It gives an event to the class's irq outlet; see [`raise::event`].
//!
//! CellGov chose the time: lv1's steps run at the commit that sets the bit.
//! On the console, PPE thread 0 takes the interrupt some time later, and no
//! source gives the delay.
//!
//! Facts: `topic:lv1.spe.type_0_interrupts`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::hw::spu_privilege_1::{
    INT_CLASS_TRANSLATION, INT_STAT_MFC_ERROR, INT_STAT_OFFSETS,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::spe::game_os_spe_by_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_time::GuestTicks;

use super::{SpeChange, SpeInterruptClass};
use crate::answer::{HypercallAnswer, HypercallRefusal, UnmodelledError};
use crate::device_interrupt::DeviceInterruptAnswer;
use crate::external::wake_returns;
use crate::group::interrupt::raise::{self, Caller, RaiseOrigin, RaiseState};
use crate::group::state::{GroupStates, StateChange};
use crate::interprocessor::RunningThreads;
use crate::return_path::SavedMsrs;

/// The interrupt packet of one class of one physical SPU.
///
/// The runtime sends it only for a status that shares a bit with the mask of
/// the class, and only once between two stores to the status register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpuInterrupt {
    /// The physical SPU, by the index that `enable_logical_spe` takes.
    pub spu: u64,
    /// The interrupt class, 0 to 2.
    pub class: usize,
    /// The word of the interrupt status register of the class.
    pub status: u64,
    /// The unit that the event's memory writes carry.
    pub unit: UnitId,
    /// The guest time that the event's memory writes carry.
    pub tick: GuestTicks,
}

/// lv1's answer to `interrupt`, with the group changes that the hypervisor
/// applies.
///
/// # Errors
///
/// Returns [`HypercallRefusal::SpuInterrupt`] in these cases:
/// - no enabled type 0 SPE holds the SPU;
/// - no source gives the outlet of the class at `firmware`;
/// - the class is 1, or a class 0 status has an MFC error bit. lv1 then
///   copies fault registers whose words no source gives;
/// - `storage` does not hold the shadow page;
/// - lv1's event, or the return of a woken or signalled thread, is a case
///   that the model does not cover;
/// - a register file of `storage` cannot settle the writes.
pub(crate) fn spu_interrupt_entry(
    interrupt: &SpuInterrupt,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
    msrs: &SavedMsrs,
    running: &RunningThreads,
) -> Result<(DeviceInterruptAnswer, Vec<StateChange>), HypercallRefusal> {
    let refusal = |error: UnmodelledError| HypercallRefusal::SpuInterrupt {
        spu: interrupt.spu,
        class: interrupt.class as u64,
        what: error.what,
    };
    let event = status_event(interrupt, firmware, groups, storage).map_err(refusal)?;
    let ppe_id = firmware.and_then(game_os_logical_ppe_id);
    let (resumed, interrupted) =
        wake_returns(ppe_id, groups, storage, msrs, running, &event.changes).map_err(refusal)?;
    let writes: Vec<ByteRange> = event
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::SharedWriteIntent { range, .. } => Some(*range),
            _ => None,
        })
        .collect();
    if storage.unsettled_by(&writes, &[]).is_some() {
        return Err(refusal(UnmodelledError::new(
            "a memory write that a device register file cannot settle",
        )));
    }
    let answer = DeviceInterruptAnswer {
        effects: event.effects,
        resumed,
        interrupted,
    };
    Ok((answer, event.changes))
}

/// The copy of the status and the event on the class's outlet, with the
/// record that the SPU sent the packet. The r3 of the answer reaches no
/// thread.
fn status_event(
    interrupt: &SpuInterrupt,
    firmware: Option<&str>,
    groups: &GroupStates,
    storage: &GuestMemory,
) -> Result<HypercallAnswer, UnmodelledError> {
    let SpuInterrupt { class, status, .. } = *interrupt;
    let group = groups.spe();
    let mut enabled = group.enabled().enabled().values();
    let spe = enabled
        .find(|enabled| enabled.spu == interrupt.spu)
        .and_then(|enabled| group.spes().spe(enabled.spe))
        .ok_or(UnmodelledError::new(
            "an interrupt of a physical SPU that no enabled type 0 SPE holds",
        ))?;
    let outlet = firmware
        .and_then(|firmware| game_os_spe_by_id(firmware, spe.id))
        .and_then(|row| row.outlets.get(class).copied())
        .ok_or(UnmodelledError::new(
            "an SPU interrupt on an irq outlet whose id no source gives",
        ))?;
    if class == INT_CLASS_TRANSLATION {
        return Err(UnmodelledError::new(
            "an SPU interrupt of class 1, for which lv1 copies MFC_DAR and MFC_DSIPR, whose words no source gives",
        ));
    }
    if class == 0 && status & INT_STAT_MFC_ERROR != 0 {
        return Err(UnmodelledError::new(
            "an SPU interrupt of a class 0 MFC error, for which lv1 copies MFC_CER, whose word no source gives",
        ));
    }
    let copy = INT_STAT_OFFSETS
        .get(class)
        .and_then(|offset| ByteRange::new(GuestAddr::new(spe.shadow_real + offset), 8))
        .filter(|range| storage.holds(range.start().raw(), range.length()))
        .ok_or(UnmodelledError::new(
            "an SPU interrupt of an SPE whose shadow page CellGov holds no storage for",
        ))?;
    let sent = SpeInterruptClass {
        spe: spe.id,
        class: class as u64,
    };
    debug_assert!(
        !group.sent().holds(sent),
        "a second interrupt packet of {sent:?} with no store to its status register"
    );
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(SpeChange::InterruptSent(sent));
    answer.effects.push(Effect::SharedWriteIntent {
        range: copy,
        bytes: WritePayload::new(status.to_be_bytes().to_vec()),
        source: interrupt.unit,
        source_time: interrupt.tick,
    });
    let state = groups.interrupt();
    let state = RaiseState {
        bitmaps: state.bitmaps(),
        ports: state.ports(),
        paused: state.paused(),
        storage,
    };
    let origin = RaiseOrigin {
        caller: Caller::Device,
        unit: interrupt.unit,
        tick: interrupt.tick,
    };
    raise::event(origin, &state, outlet, &mut answer)?;
    Ok(answer)
}

#[cfg(test)]
#[path = "tests/spu_interrupt_tests.rs"]
mod tests;
