//! Big-endian integer reads from byte slices.
//!
//! Callers check the bounds of the containing structure before reading its fields.

#[inline]
fn read_array<const N: usize>(data: &[u8], offset: usize) -> [u8; N] {
    let mut bytes = [0u8; N];
    match offset.checked_add(N).and_then(|end| data.get(offset..end)) {
        Some(src) => bytes.copy_from_slice(src),
        None => debug_assert!(
            false,
            "BE read of {N} bytes at offset {offset} exceeds slice len {}",
            data.len()
        ),
    }
    bytes
}

/// Reads a big-endian `u16` at `offset`.
///
/// In release builds, returns zero if any byte of the value is outside the slice.
///
/// # Panics
///
/// Panics in debug builds if the slice does not contain the full read.
#[inline]
#[must_use]
pub fn read_u16(data: &[u8], offset: usize) -> u16 {
    u16::from_be_bytes(read_array(data, offset))
}

/// Reads a big-endian `u32` at `offset`.
///
/// In release builds, returns zero if any byte of the value is outside the slice.
///
/// # Panics
///
/// Panics in debug builds if the slice does not contain the full read.
#[inline]
#[must_use]
pub fn read_u32(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(read_array(data, offset))
}

/// Reads a big-endian `u64` at `offset`.
///
/// In release builds, returns zero if any byte of the value is outside the slice.
///
/// # Panics
///
/// Panics in debug builds if the slice does not contain the full read.
#[inline]
#[must_use]
pub fn read_u64(data: &[u8], offset: usize) -> u64 {
    u64::from_be_bytes(read_array(data, offset))
}

#[cfg(test)]
#[path = "tests/be_tests.rs"]
mod tests;
