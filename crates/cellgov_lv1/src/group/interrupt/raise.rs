//! lv1's event function, its raise of a plug's bit, and its test of a
//! thread's status shadow against the thread's mask.
//!
//! An event on a port or irq outlet sets the object's pending byte, and
//! raises the plug's bit in the status shadow of the plug's thread; see
//! [`cellgov_ps3_abi::lv1::send_event`]. `send_event_locally` and the
//! virtual UART's receive interrupt give an event this way.
//!
//! A raised bit reaches the thread at its next return from lv1: the
//! return ANDs the shadow with the mask; see
//! [`cellgov_ps3_abi::lv1::interrupt_mask`]. A raise on a paused thread
//! wakes it when its mask holds the bit, and the thread then returns. A
//! raise on a running thread other than the caller reaches that thread
//! through an interprocessor interrupt; see [`crate::interprocessor`].
//!
//! A device interrupt gives an event with no hypercall; see
//! [`crate::device_interrupt`].

use cellgov_effects::{Effect, WritePayload};
use cellgov_event::UnitId;
use cellgov_mem::{be::read_u64, ByteRange, GuestAddr, GuestMemory};
use cellgov_ps3_abi::lv1::interrupt::{IRQ_MASK_OFFSET, IRQ_STATUS_BYTES};
use cellgov_ps3_abi::lv1::irq_plug::plug_status_bit;
use cellgov_time::GuestTicks;

use super::bitmap::{
    IrqStateBitmapKey, IrqStateBitmapState, StatusShadowWrite, SHADOW_DOUBLEWORDS,
};
use super::event_port::EventReceivePortState;
use super::pause::PausedThreadState;
use super::InterruptChange;
use crate::answer::{HypercallAnswer, UnmodelledError};
use crate::request::HypercallRequest;

/// The bytes of one status or mask doubleword.
const DOUBLEWORD_BYTES: u64 = std::mem::size_of::<u64>() as u64;

/// What runs lv1's event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Caller {
    /// A hypercall from this PPE hardware thread.
    Thread(u8),
    /// A hypercall from a unit that names no hardware thread.
    Unnamed,
    /// A device interrupt, which no thread's hypercall gives.
    Device,
}

/// What runs lv1's event, and the unit and the time that the event's
/// memory writes carry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RaiseOrigin {
    /// What runs the event.
    pub caller: Caller,
    /// The unit that the memory writes carry.
    pub unit: UnitId,
    /// The guest time that the memory writes carry.
    pub tick: GuestTicks,
}

impl From<&HypercallRequest> for RaiseOrigin {
    fn from(request: &HypercallRequest) -> Self {
        Self {
            caller: request.thread.map_or(Caller::Unnamed, Caller::Thread),
            unit: request.unit,
            tick: request.tick,
        }
    }
}

/// The interrupt state that an event reads.
pub(crate) struct RaiseState<'a> {
    /// The interrupt state bitmaps and the status shadows.
    pub bitmaps: &'a IrqStateBitmapState,
    /// The event receive ports, the irq outlets and the pending events.
    pub ports: &'a EventReceivePortState,
    /// The paused threads.
    pub paused: &'a PausedThreadState,
    /// The caller's real address space, which holds the bitmaps.
    pub storage: &'a GuestMemory,
}

/// Adds lv1's event on the port or irq outlet `id` to `answer`.
///
/// An object with a pending event gets no change. Otherwise the answer
/// sets the pending byte and, for a connected object, carries the
/// [`raise`] of its plug.
///
/// The caller gives an `id` that names an object the hypervisor holds.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section `The event function`.
///
/// # Errors
///
/// Returns the refusal text of [`raise`].
pub(crate) fn event(
    origin: RaiseOrigin,
    state: &RaiseState<'_>,
    id: u64,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    if state.ports.is_pending(id) {
        return Ok(());
    }
    answer.push_change(InterruptChange::EventPending(id));
    let connected = state
        .ports
        .port(id)
        .or_else(|| state.ports.outlet(id))
        .and_then(|object| object.connection.map(|key| (key, object.plug)));
    match connected {
        Some((key, plug)) => raise(origin, state, key, plug, answer),
        None => Ok(()),
    }
}

/// Adds lv1's raise of the plug `plug` of the thread `key` to `answer`.
///
/// A bit that the shadow holds gets no change. Otherwise the answer
/// carries these changes:
/// 1. the shadow doubleword with the bit set, which it also writes to
///    the thread's bitmap;
/// 2. for a paused thread whose mask holds the bit, the wake;
/// 3. for a running thread other than the caller,
///    [`InterruptChange::ThreadSignalled`]; see
///    [`crate::interprocessor`]. A device interrupt has no caller, so a
///    running thread of its plug gets the signal.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section `The raise function`.
///
/// # Errors
///
/// Returns the refusal text for these inputs:
/// - a plug of a running thread, from a hypercall of a unit that names
///   no hardware thread;
/// - a thread with no registered bitmap, whose shadow lv1 copies to its
///   own doublewords;
/// - a bitmap whose status or mask doubleword CellGov holds no storage
///   for.
pub(crate) fn raise(
    origin: RaiseOrigin,
    state: &RaiseState<'_>,
    key: IrqStateBitmapKey,
    plug: u8,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let (doubleword, bit) = plug_status_bit(plug);
    let index = doubleword as u8;
    let shadow = state.bitmaps.shadow(key)[usize::from(index)];
    if shadow & bit != 0 {
        return Ok(());
    }
    let paused = state.paused.thread(key.thread).is_some();
    if origin.caller == Caller::Unnamed && !paused {
        return Err(UnmodelledError::new(
            "an event on a plug of a running thread, from a unit that names no hardware thread",
        ));
    }
    let signalled = !paused && origin.caller != Caller::Thread(key.thread);
    let Some(bitmap) = state.bitmaps.bitmap(key) else {
        return Err(UnmodelledError::new(
            "an event on a plug of a thread that registered no interrupt state bitmap",
        ));
    };
    let range = |offset: u64| {
        bitmap
            .checked_add(offset + u64::from(index) * DOUBLEWORD_BYTES)
            .and_then(|address| ByteRange::new(GuestAddr::new(address), DOUBLEWORD_BYTES))
    };
    let status = range(0).filter(|range| state.storage.holds(range.start().raw(), range.length()));
    let mask = range(IRQ_MASK_OFFSET).and_then(|range| state.storage.read(range));
    let (Some(status), Some(mask)) = (status, mask) else {
        return Err(UnmodelledError::new(
            "an event on a plug whose status and mask doublewords CellGov holds no storage for",
        ));
    };
    let value = shadow | bit;
    answer.effects.push(Effect::SharedWriteIntent {
        range: status,
        bytes: WritePayload::new(value.to_be_bytes().to_vec()),
        source: origin.unit,
        source_time: origin.tick,
    });
    answer.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
        key,
        index,
        value,
    }));
    if paused && read_u64(&mask, 0) & bit != 0 {
        answer.push_change(InterruptChange::ThreadWoken(key.thread));
    }
    if signalled {
        answer.push_change(InterruptChange::ThreadSignalled(key.thread));
    }
    Ok(())
}

/// Adds lv1's clear of the plug `plug` of the thread `key` to `answer`.
///
/// The answer carries the cleared shadow doubleword when the bit was
/// set. It writes the doubleword to the thread's registered bitmap. For
/// a thread with no bitmap, lv1 stores it in its own doublewords, and
/// the answer writes nothing.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section `The clear function`.
///
/// # Errors
///
/// Returns the refusal text, and changes nothing, when CellGov holds no
/// storage for the status doubleword of the thread's bitmap.
pub(crate) fn clear(
    request: &HypercallRequest,
    bitmaps: &IrqStateBitmapState,
    storage: &GuestMemory,
    key: IrqStateBitmapKey,
    plug: u8,
    answer: &mut HypercallAnswer,
) -> Result<(), UnmodelledError> {
    let (doubleword, bit) = plug_status_bit(plug);
    let index = doubleword as u8;
    let shadow = bitmaps.shadow(key)[usize::from(index)];
    let cleared = shadow & !bit;
    if let Some(bitmap) = bitmaps.bitmap(key) {
        let range = bitmap
            .checked_add(doubleword * DOUBLEWORD_BYTES)
            .and_then(|address| ByteRange::new(GuestAddr::new(address), DOUBLEWORD_BYTES))
            .filter(|range| storage.holds(range.start().raw(), range.length()))
            .ok_or(UnmodelledError::new(
                "an IRQ plug whose status doubleword CellGov holds no storage for",
            ))?;
        answer.effects.push(Effect::SharedWriteIntent {
            range,
            bytes: WritePayload::new(cleared.to_be_bytes().to_vec()),
            source: request.unit,
            source_time: request.tick,
        });
    }
    if cleared != shadow {
        answer.push_change(InterruptChange::StatusShadow(StatusShadowWrite {
            key,
            index,
            value: cleared,
        }));
    }
    Ok(())
}

/// Whether the status shadow of the thread `key` holds a bit that the
/// thread's mask holds.
///
/// lv1 makes this test in its return, its pause step and its wake check.
/// The mask doublewords follow the status doublewords of the thread's
/// bitmap; see [`cellgov_ps3_abi::lv1::interrupt`]. A shadow of 0 holds
/// no such bit, and the test reads no mask.
///
/// Facts: `docs/reference/facts/lv1/interrupt.md`, section `The test of the shadow against the mask`.
///
/// # Errors
///
/// Returns the refusal text for a shadow with a set bit in these cases:
/// - the thread registered no bitmap, so lv1 reads its own mask
///   doublewords, which CellGov does not hold;
/// - CellGov holds no storage for the mask doublewords.
pub(crate) fn unmasked(
    bitmaps: &IrqStateBitmapState,
    key: IrqStateBitmapKey,
    storage: &GuestMemory,
) -> Result<bool, UnmodelledError> {
    let shadow = bitmaps.shadow(key);
    if shadow == [0; SHADOW_DOUBLEWORDS] {
        return Ok(false);
    }
    let Some(bitmap) = bitmaps.bitmap(key) else {
        return Err(UnmodelledError::new(
            "a raised status shadow bit of a thread that registered no interrupt state bitmap, \
             whose mask lv1 keeps in its own doublewords",
        ));
    };
    let mask = bitmap
        .checked_add(IRQ_MASK_OFFSET)
        .and_then(|address| ByteRange::new(GuestAddr::new(address), IRQ_STATUS_BYTES))
        .and_then(|range| storage.read(range));
    let Some(mask) = mask else {
        return Err(UnmodelledError::new(
            "a raised status shadow bit of a thread whose mask doublewords CellGov holds no \
             storage for",
        ));
    };
    Ok((0..SHADOW_DOUBLEWORDS)
        .zip(shadow)
        .any(|(index, doubleword)| doubleword & read_u64(&mask, index * 8) != 0))
}

#[cfg(test)]
#[path = "tests/raise_tests.rs"]
mod tests;
