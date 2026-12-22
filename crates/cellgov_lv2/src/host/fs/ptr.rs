//! Out-pointer validation shared across FS handlers.

use crate::host::Lv2Runtime;

/// Checks whether an aligned, non-null guest pointer can receive `len` bytes.
/// A null pointer fails even for an empty write because the runtime can accept an empty range at zero.
///
/// # Panics
///
/// With debug assertions enabled, panics if `align` is not a power of two.
pub(super) fn out_ptr_writable(rt: &dyn Lv2Runtime, ptr: u32, len: usize, align: u32) -> bool {
    debug_assert!(align.is_power_of_two());
    ptr != 0 && ptr & (align - 1) == 0 && rt.writable(ptr as u64, len)
}
