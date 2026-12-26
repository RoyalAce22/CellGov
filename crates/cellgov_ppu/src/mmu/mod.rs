//! Address translation for a thread with supervisor registers: real
//! addressing mode, the SLB the kernel writes, and the hashed page table
//! the hypervisor keeps, with a cache of the translations made.
//! [`translate_spe_address`] uses the same page table search for an SPE.
//!
//! A thread with no supervisor registers does not translate: its
//! effective addresses are the guest memory's addresses.

mod cache;
mod partition;
mod spe;
mod translate;

pub(crate) use cache::TranslationCache;
pub use partition::{Partition, PartitionRefusal};
pub use spe::{translate_spe_address, SpeAddressError};
#[cfg(test)]
pub(crate) use translate::whole_groups;
pub(crate) use translate::{
    no_access_page, translate_entry, Access, EntryHit, PtegHalf, Translation, PTEG_HALF_BYTES,
};

#[cfg(test)]
#[path = "tests/translate_tests.rs"]
mod translate_tests;

#[cfg(test)]
#[path = "tests/entry_hit_tests.rs"]
mod entry_hit_tests;

#[cfg(test)]
#[path = "tests/cache_tests.rs"]
mod cache_tests;

#[cfg(test)]
#[path = "tests/hypervisor_real_mode_tests.rs"]
mod hypervisor_real_mode_tests;

#[cfg(test)]
#[path = "tests/initial_real_mode_tests.rs"]
mod initial_real_mode_tests;

#[cfg(test)]
#[path = "tests/no_page_table_tests.rs"]
mod no_page_table_tests;
