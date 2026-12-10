//! The main-storage attributes that the MFC command path reads when a
//! command issues.

use cellgov_mem::GuestMemory;

/// The attributes of main storage, as an MFC command reads them.
pub trait MainStorage {
    /// Whether a byte of `[base, base + len)` is caching-inhibited storage.
    fn caching_inhibited(&self, base: u64, len: u64) -> bool;

    /// Whether a byte of `[base, base + len)` is in a read-only page of
    /// the program, which refuses a write.
    fn read_only(&self, base: u64, len: u64) -> bool;

    /// Whether a byte of `[base, base + len)` is in a span that the MFC
    /// does not translate.
    fn mfc_unmapped(&self, base: u64, len: u64) -> bool;
}

impl MainStorage for GuestMemory {
    fn caching_inhibited(&self, base: u64, len: u64) -> bool {
        self.touches_caching_inhibited(base, len)
    }

    fn read_only(&self, base: u64, len: u64) -> bool {
        self.read_only_byte(base, len).is_some()
    }

    fn mfc_unmapped(&self, base: u64, len: u64) -> bool {
        self.mfc_unmapped_byte(base, len).is_some()
    }
}

/// Main storage that holds no caching-inhibited byte, no read-only page
/// and no MFC-unmapped span.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cacheable;

impl MainStorage for Cacheable {
    fn caching_inhibited(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn read_only(&self, _base: u64, _len: u64) -> bool {
        false
    }

    fn mfc_unmapped(&self, _base: u64, _len: u64) -> bool {
        false
    }
}
