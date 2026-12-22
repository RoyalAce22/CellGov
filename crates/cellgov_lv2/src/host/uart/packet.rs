//! Big-endian field reads and writes over PS3AV packets.

use crate::host::guest_struct::GuestStruct;

pub(super) fn rd16(p: &[u8], off: usize) -> u16 {
    GuestStruct::new(p).u16_at(off)
}

pub(super) fn rd32(p: &[u8], off: usize) -> u32 {
    GuestStruct::new(p).u32_at(off)
}

/// Writes a field into a fixed-size packet record.
///
/// # Panics
///
/// Panics if the destination has fewer than `src.len()` bytes from `off`.
pub(super) fn put_bytes(dst: &mut [u8], off: usize, src: &[u8]) {
    dst[off..off + src.len()].copy_from_slice(src);
}

/// Copies the packet bytes into a buffer of the declared length. Unsent fields read as zero.
pub(super) fn padded(tx: &[u8], off: usize, len: usize) -> Vec<u8> {
    let mut pkt = vec![0u8; len];
    let end = off.saturating_add(len).min(tx.len());
    if off < end {
        pkt[..end - off].copy_from_slice(&tx[off..end]);
    }
    pkt
}
