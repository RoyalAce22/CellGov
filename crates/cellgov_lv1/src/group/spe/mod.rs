//! The logical SPE hypercalls, with the isolated SPE calls of the SELF
//! decryption path.

mod authenticate;
mod clear_status;
pub(crate) mod construct;
mod destruct;
mod disable_execution;
mod enable;
mod interrupt_mask;
mod interrupt_status;
mod irq_outlet;
mod registration;
mod run_timeout;
pub(crate) mod shadow;
mod slb;
mod tlb;
mod transition_notifier;

#[cfg(test)]
#[path = "tests/id_checks.rs"]
mod id_checks;

pub use authenticate::{SpeRequest, SpeRequestState};
pub use construct::{LogicalSpe, LogicalSpeState};
pub use enable::{EnabledSpe, EnabledSpeState};
pub use interrupt_mask::{InterruptMask, InterruptMaskState};
pub use registration::{SpeChange, SpeState};
pub(crate) use registration::{
    GROUP, LOGICAL_SPE_DESTROYED_SOURCE, LOGICAL_SPE_ENABLED_SOURCE,
    LOGICAL_SPE_INTERRUPT_MASK_SOURCE, LOGICAL_SPE_NOTIFIER_SOURCE, LOGICAL_SPE_RUN_TIMEOUT_SOURCE,
    LOGICAL_SPE_SLB_SOURCE, LOGICAL_SPE_SOURCE, SPE_REQUEST_SOURCE,
};
pub use run_timeout::{RunTimeout, RunTimeoutState};
pub use shadow::{shadow_storage, SHADOW_STORAGE_BASE, SHADOW_STORAGE_PAGES};
pub use slb::{SpeSlbEntry, SpeSlbState};
pub use transition_notifier::{TransitionNotifier, TransitionNotifierState};
