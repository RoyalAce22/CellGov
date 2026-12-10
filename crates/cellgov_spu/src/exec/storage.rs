//! The main-storage attributes that the MFC command path reads when a
//! command issues.

use cellgov_mem::GuestMemory;

/// The caching attribute of main storage, as an MFC command reads it.
pub trait MainStorage {
    /// Whether a byte of `[base, base + len)` is caching-inhibited storage.
    fn caching_inhibited(&self, base: u64, len: u64) -> bool;
}

impl MainStorage for GuestMemory {
    fn caching_inhibited(&self, base: u64, len: u64) -> bool {
        // An empty range holds no byte, even at an address inside a region.
        let end = base.saturating_add(len);
        len != 0
            && self
                .regions()
                .any(|r| r.is_caching_inhibited() && r.base() < end && base < r.base() + r.size())
    }
}

/// Main storage that holds no caching-inhibited byte.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cacheable;

impl MainStorage for Cacheable {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        false
    }
}
