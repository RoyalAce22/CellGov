//! The irq outlets that lv1 constructs for a GPU open and for a GPU
//! context.
//!
//! lv1 gives each new outlet the lowest free id of the partition's object
//! table [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. At 4.93, as the console's
//! kernel boots, each id from the id of its first port call holds an object
//! that a kernel call or the GPU open makes. Thus the lowest id at which the
//! hypervisor holds no object is lv1's answer.
//!
//! Facts: `topic:lv1.interrupt.port_id`, `lv1.gpu.open_outlets.1`,
//! `lv1.gpu.context_side_effects.4`, `lv1.gpu.context_side_effects.5`.

use super::GpuChange;
use crate::answer::{HypercallAnswer, UnmodelledError};
use crate::group::hypercall::HandlerInput;
use crate::group::interrupt::event_port::EventReceivePort;
use crate::group::interrupt::irq_plug::PlugState;
use crate::group::interrupt::object_table::{HeldIdLayout, ObjectTable};
use crate::group::interrupt::raise;
use crate::group::interrupt::InterruptChange;
use crate::request::HypercallRequest;

/// The construction at a firmware whose held ids no source gives.
const NO_HELD_IDS: UnmodelledError = UnmodelledError::new(
    "an irq outlet of the GPU at a firmware whose held object ids no source gives",
);

/// The construction while a released id is at or below the lowest id that no
/// object holds.
const RELEASED: UnmodelledError = UnmodelledError::new(
    "an irq outlet of the GPU at or above a released object id, which lv1 frees at an unknown time",
);

/// The `N` lowest free ids of the partition's object table, ascending.
///
/// # Errors
///
/// The function fails in these cases:
/// - no source gives the ids that lv1 holds before the kernel's first port
///   call at the firmware;
/// - a destruct call released an id at or below one of the results.
fn lowest_free<const N: usize>(input: &HandlerInput<'_>) -> Result<[u64; N], UnmodelledError> {
    let layout = input
        .firmware
        .and_then(HeldIdLayout::at)
        .ok_or(NO_HELD_IDS)?;
    let table = ObjectTable {
        ports: input.groups.interrupt().ports(),
        spes: input.groups.spe().spes(),
        spaces: input.groups.memory().spaces(),
    };
    let held_before_boot = |id| id < layout.first_object_id && id != layout.boot_vas_id;
    let mut free = (0..).filter(|&id| !held_before_boot(id) && !table.holds(id));
    let mut ids = [0; N];
    for (slot, id) in ids.iter_mut().zip(&mut free) {
        if table.ports.released().range(..=id).next().is_some() {
            return Err(RELEASED);
        }
        *slot = id;
    }
    Ok(ids)
}

fn construct(answer: &mut HypercallAnswer, id: u64) {
    answer.push_change(InterruptChange::OutletConstructed(EventReceivePort::new(
        id,
    )));
}

/// Adds the two outlets of a GPU open to `answer`.
///
/// # Errors
///
/// See [`lowest_free`].
pub(super) fn open(
    answer: &mut HypercallAnswer,
    input: &HandlerInput<'_>,
) -> Result<(), UnmodelledError> {
    let ids: [u64; 2] = lowest_free(input)?;
    for id in ids {
        construct(answer, id);
    }
    answer.push_change(GpuChange::OutletsOpened(ids));
    Ok(())
}

/// Adds the outlet of a new context in slot `slot` to `answer`, and gives
/// its id.
///
/// # Errors
///
/// See [`lowest_free`].
pub(super) fn construct_for_context(
    answer: &mut HypercallAnswer,
    slot: u32,
    input: &HandlerInput<'_>,
) -> Result<u64, UnmodelledError> {
    let [outlet] = lowest_free(input)?;
    construct(answer, outlet);
    answer.push_change(GpuChange::ContextOutletConstructed { slot, outlet });
    Ok(outlet)
}

/// Adds the destruction of the outlet of the context in slot `slot` to
/// `answer`. A context with no outlet adds nothing.
///
/// lv1's release function calls the destroy function of
/// `destruct_io_irq_outlet` [OFW-4.93 lv1 a:0x2199A0-0x2199BC], which clears
/// the plug's bit of a connected outlet.
///
/// Facts: `lv1.gpu.context_destructor.7`,
/// `topic:lv1.interrupt.destroy_function_of_an_outlet`.
///
/// # Errors
///
/// The function fails when no storage holds the status doubleword of the
/// outlet's plug.
pub(super) fn destruct_for_context(
    answer: &mut HypercallAnswer,
    slot: u32,
    request: &HypercallRequest,
    input: &HandlerInput<'_>,
) -> Result<(), UnmodelledError> {
    let Some(&id) = input.groups.gpu().context_outlets().get(&slot) else {
        return Ok(());
    };
    let plugs = PlugState::of(input);
    let connected = plugs.ports.outlet(id).and_then(|outlet| {
        let key = outlet.connection?;
        Some((key, outlet.plug))
    });
    if let Some((key, plug)) = connected {
        raise::clear(request, plugs.bitmaps, plugs.storage, key, plug, answer)?;
    }
    answer.push_change(InterruptChange::OutletDestructed(id));
    Ok(())
}

#[cfg(test)]
#[path = "tests/outlet_tests.rs"]
mod tests;
