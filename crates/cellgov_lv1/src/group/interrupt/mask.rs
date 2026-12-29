//! Hypercall 31, `did_update_interrupt_mask`: the call tells lv1 that the
//! mask doublewords of a thread's interrupt state bitmap changed.
//!
//! lv1 compares r4 with the calling thread; see
//! [`cellgov_ps3_abi::lv1::interrupt_mask`]. So the handler reads
//! [`HypercallRequest::thread`]. For the other thread, lv1 wakes the thread
//! from a pause or makes it enter lv1's handler, as
//! [`super::raise::raise`] does.

use cellgov_mem::GuestMemory;
use cellgov_ps3_abi::lv1::call::DID_UPDATE_INTERRUPT_MASK;
use cellgov_ps3_abi::lv1::interrupt::THREADS_PER_LOGICAL_PPE;
use cellgov_ps3_abi::lv1::interrupt_mask::{
    interrupt_mask_handler, INTERRUPT_MASK_PPE_ID_R3, INTERRUPT_MASK_THREAD_R3,
};
use cellgov_ps3_abi::lv1::ppe::game_os_logical_ppe_id;
use cellgov_ps3_abi::lv1::status::{zero_extended, LV1_SUCCESS};

use super::bitmap::IrqStateBitmapKey;
use super::raise::unmasked;
use super::{held_back, InterruptChange, InterruptGroupState};
use crate::answer::{HypercallAnswer, HypercallDisposition, HypercallRefusal, UnmodelledError};
use crate::group::hypercall::Hypercall;
use crate::request::HypercallRequest;

/// The hypercalls this module answers.
pub(crate) const HYPERCALLS: &[Hypercall] = &[Hypercall {
    number: DID_UPDATE_INTERRUPT_MASK,
    name: "did_update_interrupt_mask",
    cost: None,
    handler: |request, input| {
        held_back::mask_update(request, input).unwrap_or_else(|| {
            let interrupt = input.groups.interrupt();
            update_mask(request, input.firmware, interrupt, input.storage)
        })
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

/// lv1's own r3 with r4 to r10 cleared.
fn lv1_answer(r3: u64) -> HypercallDisposition {
    HypercallDisposition::Answered(HypercallAnswer::lv1_status(r3, []))
}

/// Hypercall 31: the mask of thread r4 of the logical PPE r3 changed.
///
/// For the calling thread, the answer is r3 = 0 with r4 to r10 cleared,
/// and no change. The hypervisor's return then tests the thread's status
/// shadow against the new mask, as lv1's return does. It raises the
/// external interrupt for a bit that the shadow and the mask both hold.
///
/// For the other thread, the answer has the same registers and the change
/// of [`notify`].
///
/// A call that fails one of lv1's checks gets lv1's own r3, with r4 to
/// r10 cleared. See [`INTERRUPT_MASK_PPE_ID_R3`] for the checks and their
/// order.
///
/// The registered handler also refuses some calls while an event is due; see
/// [`held_back::mask_update`]. This function is a refusal in these cases:
/// - no lv1 image read shows the handler for `firmware`;
/// - no source gives the logical PPE id for `firmware`;
/// - the request names no hardware thread;
/// - [`notify`] refuses.
pub(crate) fn update_mask(
    request: &HypercallRequest,
    firmware: Option<&str>,
    interrupt: &InterruptGroupState,
    storage: &GuestMemory,
) -> HypercallDisposition {
    let Some(firmware) = firmware.filter(|fw| interrupt_mask_handler(fw).is_some()) else {
        return refuse(
            request,
            "an interrupt mask update at a firmware whose lv1 handler is not read",
        );
    };
    let Some(logical_ppe_id) = game_os_logical_ppe_id(firmware) else {
        return refuse(
            request,
            "an interrupt mask update at a firmware whose logical PPE id no source gives",
        );
    };
    if request.r(3) != logical_ppe_id {
        return lv1_answer(INTERRUPT_MASK_PPE_ID_R3);
    }
    let Some(thread) = u8::try_from(request.r(4))
        .ok()
        .filter(|&t| u64::from(t) < THREADS_PER_LOGICAL_PPE)
    else {
        return lv1_answer(INTERRUPT_MASK_THREAD_R3);
    };
    let Some(caller) = request.thread else {
        return refuse(
            request,
            "an interrupt mask update from a unit that names no hardware thread",
        );
    };
    let mut answer = HypercallAnswer::lv1_status(zero_extended(LV1_SUCCESS), []);
    if caller != thread {
        let key = IrqStateBitmapKey {
            ppe_id: logical_ppe_id,
            thread,
        };
        match notify(interrupt, key, storage) {
            Ok(Some(change)) => answer.push_change(change),
            Ok(None) => {}
            Err(error) => return error.refusal(request),
        }
    }
    HypercallDisposition::Answered(answer)
}

/// The change that a mask update gives the thread `key`, which is not the
/// caller.
///
/// A paused thread wakes when its status shadow holds a bit that its mask
/// holds. Otherwise it stays paused, with no change. A thread that is not
/// paused gets lv1's interprocessor interrupt; see [`crate::interprocessor`].
///
/// lv1 sends that interrupt to a paused thread too, after the wake check.
/// The answer carries none, as for a raise on a paused thread: the thread
/// runs no partition code that the interrupt can enter.
///
/// Facts: `hcall:did_update_interrupt_mask`,
/// `lv1.interrupt.interprocessor_interrupt_take.17`.
///
/// # Errors
///
/// Returns the refusal text of [`unmasked`] for a paused thread.
fn notify(
    interrupt: &InterruptGroupState,
    key: IrqStateBitmapKey,
    storage: &GuestMemory,
) -> Result<Option<InterruptChange>, UnmodelledError> {
    if interrupt.paused().thread(key.thread).is_none() {
        return Ok(Some(InterruptChange::ThreadSignalled(key.thread)));
    }
    let wakes = unmasked(interrupt.bitmaps(), key, storage)?;
    Ok(wakes.then_some(InterruptChange::ThreadWoken(key.thread)))
}

#[cfg(test)]
#[path = "tests/mask_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/mask_other_thread_tests.rs"]
mod other_thread_tests;
