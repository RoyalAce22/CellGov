//! The main-storage attributes that the MFC command path reads when a
//! command issues.

use cellgov_exec::AreaMfc;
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

    /// The MFC of the area that the SPU is behind. It gives the main storage
    /// of each command of such an SPU, in place of the other methods.
    fn area_mfc(&self) -> Option<&dyn AreaMfc> {
        None
    }
}

/// The main storage that the execution unit gives one step.
pub(crate) struct StepStorage<'a> {
    pub(crate) memory: &'a GuestMemory,
    pub(crate) area_mfc: Option<&'a dyn AreaMfc>,
}

impl MainStorage for StepStorage<'_> {
    fn caching_inhibited(&self, base: u64, len: u64) -> bool {
        self.memory.caching_inhibited(base, len)
    }

    fn read_only(&self, base: u64, len: u64) -> bool {
        self.memory.read_only(base, len)
    }

    fn mfc_unmapped(&self, base: u64, len: u64) -> bool {
        self.memory.mfc_unmapped(base, len)
    }

    fn area_mfc(&self) -> Option<&dyn AreaMfc> {
        self.area_mfc
    }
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
