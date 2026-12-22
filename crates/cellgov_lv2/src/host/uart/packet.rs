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
/// Panics if `src` does not fit at `off`. The field offset and record length must agree.
pub(super) fn put_bytes(dst: &mut [u8], off: usize, src: &[u8]) {
    dst[off..off + src.len()].copy_from_slice(src);
}

/// A packet padded with zeros to its declared length. Short sends can read the padded fields.
pub(super) fn padded(tx: &[u8], off: usize, len: usize) -> Vec<u8> {
    let mut pkt = vec![0u8; len];
    let end = off.saturating_add(len).min(tx.len());
    if off < end {
        pkt[..end - off].copy_from_slice(&tx[off..end]);
    }
    pkt
}
