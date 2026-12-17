//! Normalized observation types for cross-runner comparison. The
//! aggregate [`Observation`] / [`ObservationMetadata`] live here; the
//! constituent types are decomposed across submodules by concern.

mod event;
mod hashes;
mod mask;
mod memory;
mod model;
mod outcome;

pub use event::{ObservedEvent, ObservedEventKind};
pub use hashes::{ObservedHashes, CHECKPOINT_HASH_SCHEME, LEGACY_CHECKPOINT_HASH_SCHEME};
pub use mask::{blank_volatile, first_unblanked};
pub use memory::{NamedMemoryRegion, CODE_REGION_NAME};
pub use model::{Observation, ObservationMetadata};
pub use outcome::ObservedOutcome;
