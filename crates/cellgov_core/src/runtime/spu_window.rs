//! MFC transfers into the SPU thread window: the effective addresses at
//! which LV2 maps each SPU thread of a group, its local store and then
//! its problem-state area.
//!
//! A transfer into the window of its issuer's own group reaches the
//! target unit instead of main storage. Each slot of the window holds
//! one thread's local store, then its problem-state registers. Of
//! those, a 4-byte put reaches the two signal-notification registers
//! and the inbound mailbox. Any other access into a slot is refused as
//! a data-storage fault.
//!
//! A transfer into the issuer's own slot is a local-store copy. It
//! reads its source and writes its destination when it completes, as
//! every transfer does.
//!
//! [CBEA p:37 s:3.2] a local store can be aliased into the main storage domain.
//! [CBEA p:38 s:3.2.1] an MFC effective address can name an aliased local store, its own included.

use cellgov_dma::{
    classify_window_offset, DmaCompletion, DmaDirection, MfcCommandError, WindowSlotTarget,
};
use cellgov_event::UnitId;
use cellgov_exec::SignalNotifier;
use cellgov_lv2::thread_group::{ThreadGroupTable, MAX_SLOTS_PER_GROUP};
use cellgov_ps3_abi::lv2::spu::thread_window;

/// Where a transfer into the SPU thread window lands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowTarget {
    /// A range of `unit`'s local store, from `lsa`.
    LocalStore {
        /// The unit whose local store the transfer reaches.
        unit: UnitId,
        /// The local-store address of the transfer's first byte.
        lsa: u32,
    },
    /// One of `unit`'s signal-notification registers.
    Signal {
        /// The unit whose register the put writes.
        unit: UnitId,
        /// The register.
        register: SignalNotifier,
    },
    /// `unit`'s inbound mailbox.
    InboundMailbox {
        /// The unit whose mailbox the put writes.
        unit: UnitId,
    },
}

/// The slot of an issuer's group window that an effective address names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum WindowSlot {
    /// The address resolves in main storage. It is outside the window,
    /// or the issuer is in no thread group.
    Outside,
    /// A slot that this unit holds as a thread of the issuer's group.
    Held(UnitId),
    /// A slot that no thread of the issuer's group holds.
    Empty,
}

/// The slot of `issuer`'s group window that `ea` names.
pub(super) fn window_slot(groups: &ThreadGroupTable, issuer: UnitId, ea: u64) -> WindowSlot {
    let end = thread_window::BASE + u64::from(MAX_SLOTS_PER_GROUP) * thread_window::STRIDE;
    if !(thread_window::BASE..end).contains(&ea) {
        return WindowSlot::Outside;
    }
    // A transfer can complete after its issuer stops.
    let Some(group) = groups.group_of(issuer) else {
        return WindowSlot::Outside;
    };
    let slot = (ea - thread_window::BASE) / thread_window::STRIDE;
    // The slot is below MAX_SLOTS_PER_GROUP, so the thread id fits.
    let thread = group
        .checked_mul(MAX_SLOTS_PER_GROUP)
        .and_then(|base| base.checked_add(slot as u32));
    thread
        .and_then(|thread| groups.unit_for_thread(thread))
        .map_or(WindowSlot::Empty, WindowSlot::Held)
}

/// Where `c` lands in its issuer's group window, or `None` for a
/// transfer outside the window or an issuer in no thread group, which
/// resolves in main storage.
///
/// `Some(Err(_))` is a range in the window that names no thread or no
/// register the transfer can reach.
pub(super) fn window_target(
    groups: &ThreadGroupTable,
    c: &DmaCompletion,
) -> Option<Result<WindowTarget, MfcCommandError>> {
    let range = match c.direction() {
        DmaDirection::Put => c.destination(),
        DmaDirection::Get => c.source(),
    };
    let (ea, len) = (range.start().raw(), range.length());
    if len == 0 {
        return None;
    }
    let unit = match window_slot(groups, c.issuer(), ea) {
        WindowSlot::Outside => return None,
        WindowSlot::Empty => return Some(Err(MfcCommandError::DataStorage { ea })),
        WindowSlot::Held(unit) => unit,
    };
    let offset = (ea - thread_window::BASE) % thread_window::STRIDE;
    Some(
        classify_window_offset(offset, len, c.direction(), ea).map(|target| match target {
            WindowSlotTarget::LocalStore { lsa } => WindowTarget::LocalStore { unit, lsa },
            WindowSlotTarget::Signal1 => WindowTarget::Signal {
                unit,
                register: SignalNotifier::One,
            },
            WindowSlotTarget::Signal2 => WindowTarget::Signal {
                unit,
                register: SignalNotifier::Two,
            },
            WindowSlotTarget::InboundMailbox => WindowTarget::InboundMailbox { unit },
        }),
    )
}

#[cfg(test)]
#[path = "tests/spu/spu_window_tests.rs"]
mod tests;
