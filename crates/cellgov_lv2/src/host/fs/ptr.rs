//! Out-pointer validation shared across FS handlers.

use crate::host::Lv2Runtime;

/// Checks whether `ptr` meets `align` and can receive `len` bytes in guest memory.
/// If `ptr` is null, the check fails even when `len` is zero.
///
/// # Panics
///
/// With debug assertions enabled, panics if `align` is not a power of two.
pub(super) fn out_ptr_writable(rt: &dyn Lv2Runtime, ptr: u32, len: usize, align: u32) -> bool {
    debug_assert!(align.is_power_of_two());
    ptr != 0 && ptr & (align - 1) == 0 && rt.writable(ptr as u64, len)
}
