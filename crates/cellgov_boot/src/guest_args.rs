//! PS3 process-start argument block for the primary PPU thread.
//!
//! The block is a pointer table carved off the top of the primary
//! stack -- argv pointers, NULL, envp pointers, NULL -- followed by
//! the NUL-terminated strings those pointers name. The primary
//! thread's r1 lands at least [`ENTRY_FRAME_RESERVE`] below the block,
//! and the entry receives r3=argc, r4=argv, r5=envp.

// The layout follows the PPE 64-bit initial stack frame. The padding
// between the tables and the strings is free, so this port picks the
// even-slot table padding and the 0x10 string granule. It builds no
// auxiliary vector, so R6 stays null at entry.
// Facts: `docs/reference/facts/hw/ppu.md`, section `The initial stack frame`.

/// The only argument the reference console passes to a launched title.
///
/// The capture `ppu_entry_argv` shows this block:
/// - argc is 1.
/// - argv\[1\] and envp\[0\] are NULL.
/// - The block ends at the top of the primary stack.
pub(crate) const TITLE_ARGV0: &str = "/app_home/PS3_GAME/USRDIR/EBOOT.BIN";

/// One u64 pointer slot in the table.
const SLOT: u64 = 8;

/// String storage granule.
const STRING_ALIGN: u64 = 0x10;

/// Gap between the entry r1 and the block base. A callee stores CR at
/// 8(r1) and LR at 16(r1), and may spill into the rest of its caller's
/// 0x70-byte minimum frame -- the header plus the parameter save area.
/// With r1 == block base, the entry function's prologue would overwrite
/// the argv pointer table.
///
/// [CBE-Handbook p:398 s:14.3] A callee reaches its caller's parameter save
/// area 48 bytes off the back chain, and that area is at least 64 bytes, so
/// the smallest frame a caller must have provided is 0x70.
const ENTRY_FRAME_RESERVE: u64 = 0x70;

/// Why `build_args_block` could not lay out the guest argv block.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub enum GuestArgsError {
    /// One argument holds a NUL, which would truncate it in the guest.
    #[error("argv[{index}] contains a NUL byte; guest strings are NUL-terminated")]
    ArgContainsNul {
        /// Index into the argv the caller supplied.
        index: usize,
    },
    /// The block plus the entry frame reserve below it does not fit
    /// between the stack's base and its top.
    #[error(
        "args block of {total} bytes plus a 0x70-byte entry frame reserve \
         does not fit the 0x{room:08x} bytes of the primary stack"
    )]
    BlockTooLarge {
        /// Bytes the pointer table and string storage need.
        total: u64,
        /// Bytes from the stack's base to its top.
        room: u64,
    },
}

/// A fully laid-out args block ready to commit at `base`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct GuestArgsBlock {
    /// Guest address of the block (== `argv_addr`).
    pub base: u64,
    /// Highest primary-thread r1 that clears the block:
    /// [`ENTRY_FRAME_RESERVE`] below `base`, so the entry function's
    /// linkage-area stores cannot reach the pointer table.
    pub initial_r1: u64,
    /// Block image: pointer table then string storage.
    pub bytes: Vec<u8>,
    /// r3.
    pub argc: u64,
    /// r4: address of the argv pointer array (== `base`).
    pub argv_addr: u64,
    /// r5: address of the envp pointer array. CellGov passes no
    /// environment, so this points at the NULL terminator slot.
    pub envp_addr: u64,
}

/// Lay out `args` below `stack_top`, the first address past the stack.
///
/// `stack_base` is the lowest address of the stack. An empty slice
/// gives a valid argc=0 block.
///
/// # Errors
///
/// [`GuestArgsError::ArgContainsNul`] and
/// [`GuestArgsError::BlockTooLarge`] (checked against the room between
/// `stack_base` and `stack_top`).
pub(crate) fn build_args_block(
    stack_base: u64,
    stack_top: u64,
    args: &[String],
) -> Result<GuestArgsBlock, GuestArgsError> {
    for (index, arg) in args.iter().enumerate() {
        if arg.as_bytes().contains(&0) {
            return Err(GuestArgsError::ArgContainsNul { index });
        }
    }
    let n = args.len() as u64;
    // argv pointers + argv NULL + envp NULL, padded to an even slot
    // count so string storage starts 16-aligned.
    let slots = (n + 2).next_multiple_of(2);
    let table_size = slots * SLOT;
    let data_size: u64 = args
        .iter()
        .map(|a| (a.len() as u64 + 1).next_multiple_of(STRING_ALIGN))
        .sum();
    let total = table_size + data_size;
    // The r1 below the argument block consumes one entry frame.
    // Equality is valid: initial_r1 then lands exactly at the
    // stack base, which is part of the stack range.
    let room = stack_top.saturating_sub(stack_base);
    if total + ENTRY_FRAME_RESERVE > room {
        return Err(GuestArgsError::BlockTooLarge { total, room });
    }
    let base = stack_top - total;

    let mut bytes = vec![0u8; total as usize];
    let mut string_addr = base + table_size;
    for (i, arg) in args.iter().enumerate() {
        bytes[i * 8..i * 8 + 8].copy_from_slice(&string_addr.to_be_bytes());
        let off = (string_addr - base) as usize;
        bytes[off..off + arg.len()].copy_from_slice(arg.as_bytes());
        string_addr += (arg.len() as u64 + 1).next_multiple_of(STRING_ALIGN);
    }
    debug_assert_eq!(string_addr, base + total, "string storage misaccounted");

    Ok(GuestArgsBlock {
        base,
        initial_r1: base - ENTRY_FRAME_RESERVE,
        bytes,
        argc: n,
        argv_addr: base,
        envp_addr: base + (n + 1) * SLOT,
    })
}

#[cfg(test)]
#[path = "tests/guest_args_tests.rs"]
mod tests;
