//! Stack blocks and placement for child PPU threads.

/// Size in bytes of the minimum PPC64 ELFv1 stack frame.
pub use cellgov_ps3_abi::hw::address_space::PS3_ABI_MIN_STACK_FRAME as ABI_MIN_STACK_FRAME;

/// A reserved stack block for a child PPU thread.
///
/// Construction enforces `size >= ABI_MIN_STACK_FRAME`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThreadStack {
    pub(crate) base: u64,
    pub(crate) size: u64,
}

impl ThreadStack {
    /// Construct a stack block.
    ///
    /// # Panics
    /// If `size < ABI_MIN_STACK_FRAME`.
    pub fn new(base: u64, size: u64) -> Self {
        assert!(
            size >= ABI_MIN_STACK_FRAME,
            "ThreadStack::new: size {size} < {ABI_MIN_STACK_FRAME} would underflow initial_sp",
        );
        Self { base, size }
    }

    /// Lowest address of the reserved block (inclusive).
    pub fn base(&self) -> u64 {
        self.base
    }

    /// Block size in bytes.
    pub fn size(&self) -> u64 {
        self.size
    }

    /// Returns the initial `r1` value for the child thread.
    ///
    /// CellGov reserves one minimum frame above `r1` for every PPU thread, the primary included.
    ///
    /// [CBE-Handbook p:396 s:14.3.1.3] The PPE loader starts a program with `r1` pointing to a quadword-aligned frame with a null back chain.
    ///
    /// # Panics
    ///
    /// In debug builds, panics if `size` is less than `ABI_MIN_STACK_FRAME`.
    /// With overflow checks enabled, panics if `base + size` exceeds `u64::MAX`.
    pub fn initial_sp(&self) -> u64 {
        debug_assert!(
            self.size >= ABI_MIN_STACK_FRAME,
            "ThreadStack::initial_sp: size {} < {ABI_MIN_STACK_FRAME} would underflow",
            self.size,
        );
        self.base + self.size - ABI_MIN_STACK_FRAME
    }

    /// Upper bound of the reserved block (exclusive).
    pub fn end(&self) -> u64 {
        self.base + self.size
    }
}

/// Lowest address of the child-stack arena; sits directly above the
/// primary thread's stack region.
pub const CHILD_STACK_BASE: u64 = cellgov_ps3_abi::hw::address_space::PS3_CHILD_STACKS_BASE;

/// End (exclusive) of the child-stack arena: the end of the stack
/// segment.
pub const CHILD_STACK_END: u64 =
    CHILD_STACK_BASE + cellgov_ps3_abi::hw::address_space::PS3_CHILD_STACKS_SIZE as u64;

/// Place a stack at the lowest available aligned address in the child-stack arena.
///
/// Supply the `(base, size)` of each thread that the kernel still holds.
/// A block outside the arena does not constrain placement.
/// Once the table removes a thread, the allocator can reuse its range.
/// Alignment is at least 16 bytes. If `align` exceeds 16, supply a power of two.
///
/// Returns `None` in either case:
///
/// - The arena has no suitable free range.
/// - `size` is less than `ABI_MIN_STACK_FRAME`.
pub fn place_child_stack(
    live: impl IntoIterator<Item = (u64, u64)>,
    size: u64,
    align: u64,
) -> Option<ThreadStack> {
    if size < ABI_MIN_STACK_FRAME {
        return None;
    }
    let mask = align.max(0x10) - 1;
    let mut held: Vec<(u64, u64)> = live
        .into_iter()
        .filter(|&(base, len)| len > 0 && base < CHILD_STACK_END)
        .map(|(base, len)| (base, base.saturating_add(len)))
        .filter(|&(_, end)| end > CHILD_STACK_BASE)
        .collect();
    held.sort_unstable();
    let mut cursor = CHILD_STACK_BASE;
    for (start, end) in held
        .into_iter()
        .chain(std::iter::once((CHILD_STACK_END, CHILD_STACK_END)))
    {
        let base = cursor.checked_add(mask)? & !mask;
        if base.checked_add(size)? <= start {
            return Some(ThreadStack { base, size });
        }
        cursor = cursor.max(end);
    }
    None
}

#[cfg(test)]
#[path = "tests/stack_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/child_stack_console_tests.rs"]
mod child_stack_console_tests;
