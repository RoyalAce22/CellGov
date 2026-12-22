//! Guest addresses and checked byte offsets.

/// A location in the guest's flat address space, in bytes from zero.
///
/// Use [`GuestAddr::checked_offset`] to detect address overflow.
/// PowerPC effective address calculation adds a signed offset or an index in 64 bits
/// [PPC-Book1 p:15 s:1.12 Storage Addressing].
///
/// The type has no `Default` and no `u64` conversion traits, because address 0 is a real guest
/// address. It has no `Add<u64>`, because an overflow must not wrap.
///
/// Serde uses a bare `u64` for the address.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    derive_more::Display,
    derive_more::LowerHex,
)]
#[repr(transparent)]
#[serde(transparent)]
#[display("0x{_0:016x}")]
pub struct GuestAddr(u64);

impl GuestAddr {
    /// The lowest possible guest address.
    pub const ZERO: Self = Self(0);

    /// Lift a raw `u64` into the guest address space.
    #[inline]
    pub const fn new(raw: u64) -> Self {
        Self(raw)
    }

    /// Return the underlying byte offset.
    #[inline]
    pub const fn raw(self) -> u64 {
        self.0
    }

    /// Advance this address by a signed byte displacement.
    /// Returns `None` on overflow above `u64::MAX` or underflow below 0.
    ///
    /// The caller applies any limits of its address space when it accesses memory.
    ///
    /// Facts: `hw.ppu.address.sf0_access`, `hw.ppu.address.real_mode_range`.
    #[inline]
    pub const fn checked_offset(self, displacement: i64) -> Option<Self> {
        if displacement >= 0 {
            match self.0.checked_add(displacement as u64) {
                Some(v) => Some(Self(v)),
                None => None,
            }
        } else {
            // The magnitude of i64::MIN fits in u64.
            match self.0.checked_sub(displacement.unsigned_abs()) {
                Some(v) => Some(Self(v)),
                None => None,
            }
        }
    }

    /// Distance in bytes from `earlier` to `self`, or `None` if `earlier > self`.
    #[inline]
    pub const fn checked_distance_from(self, earlier: GuestAddr) -> Option<u64> {
        self.0.checked_sub(earlier.0)
    }
}

#[cfg(test)]
#[path = "tests/addr_tests.rs"]
mod tests;
