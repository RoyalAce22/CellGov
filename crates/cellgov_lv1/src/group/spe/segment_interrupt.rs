//! The class 2 interrupt of a type 1 SPE that runs a program segment
//! request, as the partition's calls read, clear and end it.
//!
//! lv1 keeps the status in its interrupt object of the class. It adds a bit
//! when the physical SPU sends the interrupt, and the clear call removes it.
//! The only bit that CellGov's SPE sets is that of the outbound interrupt
//! mailbox.
//!
//! Facts: `topic:lv1.spe.type_1_interrupts`.

use cellgov_effects::{Effect, WritePayload};
use cellgov_mem::{ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::end_of_interrupt::END_OF_INTERRUPT_NOT_PENDING_R3;
use cellgov_ps3_abi::lv1::spe::{game_os_spe_by_id, LOGICAL_SPE_TYPE_1, SPE_IRQ_CLASSES};
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};
use cellgov_ps3_abi::lv2::spu::raw_spu::INT_STAT_MAILBOX;

use super::segment_completion::{MAILBOX_CLASS, MAILBOX_STATUS_COPY};
use super::segment_load::{SegmentChange, SegmentLoad};
use super::SpeState;
use crate::answer::{HypercallAnswer, HypercallDisposition, UnmodelledError};
use crate::group::interrupt::bitmap::IrqStateBitmapKey;
use crate::group::interrupt::end_of_interrupt::EndState;
use crate::group::interrupt::raise::{self, RaiseState};
use crate::group::interrupt::InterruptChange;
use crate::request::HypercallRequest;

const OTHER_CLASS: UnmodelledError = UnmodelledError::new(
    "an interrupt status call of class 0 or 1 on an SPE that runs a request, whose program CellGov does not run",
);

const FULL_MAILBOX: UnmodelledError = UnmodelledError::new(
    "an SPE interrupt status clear of the mailbox bit before the partition reads the mailbox word, which sets the bit again",
);

/// The answer of hypercall 67 for the class r4 of the SPE of `load`: the
/// kept status in r4. lv1 reads no register of the SPU and writes no copy.
///
/// The call is a refusal for the classes 0 and 1. The SPE program can cause
/// an interrupt of these classes, and CellGov does not run it.
pub(super) fn status(request: &HypercallRequest, load: &SegmentLoad) -> HypercallDisposition {
    if request.r(4) != MAILBOX_CLASS as u64 {
        return OTHER_CLASS.refusal(request);
    }
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(
        zero_extended(LV1_SUCCESS),
        [load.status],
    ))
}

/// The answer of hypercall 66 for the class r4 of an SPE r3 that runs a
/// request: the bits of r5 leave the status, and lv1 copies what remains to
/// the shadow page.
///
/// The answer is `None` when r3 names no such SPE, and for a class above 2,
/// which lv1 refuses before it reads r3. An SPE that runs a request is held,
/// and its firmware is one whose lv1 is read, so no other check of the call
/// comes first.
///
/// The call is a refusal in these cases:
/// - the class is 0 or 1, as in [`status`];
/// - r5 names the mailbox bit while the mailbox holds a word. The SPU then
///   sets the bit again, and lv1 gets a new interrupt at a time that no
///   source gives;
/// - `storage` does not hold the shadow page.
pub(super) fn clear(
    request: &HypercallRequest,
    group: &SpeState,
    storage: &GuestMemory,
) -> Option<HypercallDisposition> {
    let (id, class, bits) = (request.r(3), request.r(4), request.r(5));
    let load = group.segments().loads().get(&id)?;
    if class >= SPE_IRQ_CLASSES as u64 {
        return None;
    }
    if class != MAILBOX_CLASS as u64 {
        return Some(OTHER_CLASS.refusal(request));
    }
    // [CBEA p:268 s:21.5.3] The status bit M is set whenever the outbound interrupt mailbox is not empty.
    if load.mailbox.is_some() && bits & INT_STAT_MAILBOX != 0 {
        return Some(FULL_MAILBOX.refusal(request));
    }
    let copy = (load.status & !bits).to_be_bytes().to_vec();
    let at = GuestAddr::new(group.spes().spe(id)?.shadow_real + MAILBOX_STATUS_COPY);
    let Some(range) = ByteRange::new(at, copy.len() as u64)
        .filter(|range| storage.holds(range.start().raw(), range.length()))
    else {
        let what = "an SPE interrupt status clear whose shadow page CellGov holds no storage for";
        return Some(UnmodelledError::new(what).refusal(request));
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.effects.push(Effect::SharedWriteIntent {
        range,
        bytes: WritePayload::new(copy),
        source: request.unit,
        source_time: request.tick,
    });
    answer.push_change(SegmentChange::StatusCleared { spe: id, bits });
    Some(HypercallDisposition::Answered(answer))
}

/// Whether the node of the irq outlet `outlet` gives the outlet another
/// event at an end of interrupt, or `None` when `outlet` is not an outlet of
/// a type 1 SPE.
///
/// lv1 gives the event while the kept status holds a bit of the class's
/// mask. The status holds a bit only for class 2, and only while the SPE
/// runs a request: the construct and the end of a request leave it 0.
fn node_raise(group: &SpeState, firmware: &str, outlet: u64) -> Option<bool> {
    let type_1 = group.spes().spes().values();
    type_1
        .filter(|spe| spe.spe_type == LOGICAL_SPE_TYPE_1)
        .find_map(|spe| {
            let outlets = game_os_spe_by_id(firmware, spe.id)?.outlets;
            let class = outlets.iter().position(|&id| id == outlet)?;
            let status = match group.segments().loads().get(&spe.id) {
                Some(load) if class == MAILBOX_CLASS => load.status,
                _ => 0,
            };
            let mask = group.masks().masks().get(&(spe.id, class as u64));
            Some(mask.is_some_and(|mask| mask.mask & status != 0))
        })
}

/// The answer of hypercall 30 for the object `id` on the plug `plug` of the
/// thread `key`, or `None` when `id` is not an outlet of a type 1 SPE.
///
/// As for each other object, the call checks that the outlet is pending,
/// clears its event and clears its bit. The outlet then gets another event
/// while the status of its class holds a bit of the class's mask.
pub(crate) fn end_of_interrupt(
    request: &HypercallRequest,
    firmware: &str,
    state: &EndState<'_>,
    key: IrqStateBitmapKey,
    plug: u8,
    id: u64,
) -> Option<HypercallDisposition> {
    let raises_again = node_raise(state.spe, firmware, id)?;
    if !state.interrupt.ports().is_pending(id) {
        return Some(HypercallDisposition::Answered(HypercallAnswer::lv1_status(
            END_OF_INTERRUPT_NOT_PENDING_R3,
            [],
        )));
    }
    let answer = clear_and_raise(request, state, key, plug, id, raises_again);
    Some(match answer {
        Ok(answer) => HypercallDisposition::Answered(answer),
        Err(error) => error.refusal(request),
    })
}

/// The answer that clears the event of `id` and, with `raises_again`, gives
/// the next one.
fn clear_and_raise(
    request: &HypercallRequest,
    state: &EndState<'_>,
    key: IrqStateBitmapKey,
    plug: u8,
    id: u64,
    raises_again: bool,
) -> Result<HypercallAnswer, UnmodelledError> {
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    answer.push_change(InterruptChange::EventCleared(id));
    let bitmaps = state.interrupt.bitmaps();
    raise::clear(request, bitmaps, state.storage, key, plug, &mut answer)?;
    if raises_again {
        let after = state.interrupt.after(&answer.changes);
        let raise_state = RaiseState {
            bitmaps: after.bitmaps(),
            ports: after.ports(),
            paused: after.paused(),
            storage: state.storage,
        };
        raise::event(request.into(), &raise_state, id, &mut answer)?;
    }
    Ok(answer)
}

#[cfg(test)]
#[path = "tests/segment_interrupt_tests.rs"]
mod tests;
