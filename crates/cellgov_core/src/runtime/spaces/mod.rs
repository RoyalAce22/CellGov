//! Per-process address spaces and explicit process-shared mappings.
//!
//! Untagged units use space 0, the boot process's space. Each unit's
//! execution, syscall parameters, and commit use its own space.
//!
//! A shared segment may have several views in one or more spaces. The
//! commit pipeline fans out shared-write intents and RSX label and report
//! timer writes to sibling views in the same batch.
//! Reservations are space-scoped. Fanout clears reservations that cover
//! the translated range and preserves the writer's exemption.
//!
//! DMA uses space 0 for main storage and fans out writes to shared views.
//! Transfers through the SPU thread window reach the target unit.

mod fanout;
mod hash;
mod lifecycle;
mod shared;
mod table;

pub(super) use fanout::fanout_targets;
pub(super) use table::{
    resolve_commit_targets, resolve_space_memory, resolve_space_memory_for_write,
    resolve_unit_memory, resolve_unit_reservations, SpaceTable,
};
pub use table::{AddressSpaceId, SpaceError};

#[cfg(test)]
#[path = "tests/spaces_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/space_reservation_lanes_tests.rs"]
mod space_reservation_lanes_tests;

#[cfg(test)]
#[path = "tests/shared_view_refusal_tests.rs"]
mod shared_view_refusal_tests;
