//! Plans and removes installed games from their store records.
//! Optional verification checks each live tree against its record before removal.
//!
//! # Invariants
//!
//! - The plan checks the record kind and tree path against the requested entry.
//! - When removing both, the teardown removes updates before the base.
//! - The teardown renames each live tree to a hidden tombstone before removal.
//!   It removes the record and any selected RAP before deleting the tombstone.
//!   A retry can clear a leftover tombstone while the entry still has its record.

mod error;
mod plan;
mod run;

pub use error::GameUninstallError;
pub use plan::{plan, EntryVersion, PlannedEntry, UninstallPlan, UninstallScope};
pub use run::{execute, uninstall, GameUninstallOutcome, RemovedEntry, UninstallOptions};
