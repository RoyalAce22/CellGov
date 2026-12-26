//! The `lswi` / `lswx` / `stswi` / `stswx` string cores.

use crate::exec::memory_helpers::{buffer_store, check_store, load_ze, LoadPort, Width};
use crate::exec::ExecuteVerdict;
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;

/// Whether GPR `r` is one of the registers an `n`-byte load string fills
/// from `rt`: four bytes to a register, wrapping at r31 -> r0.
pub(crate) fn string_loads_into(rt: u8, n: usize, r: u8) -> bool {
    (usize::from(r) + 32 - usize::from(rt)) % 32 < n.div_ceil(4)
}

/// The bytes an invalid-form `n`-byte load string from `rt` loads before
/// it reaches the first register of `collide` that it fills: four for
/// each register ahead of it.
///
/// [CBE-Handbook p:254 s:9.5.9] For an invalid form whose RA is in the range, the PPE completes the loads up to the collision and takes the interrupt there.
pub(crate) fn bytes_before_collision(rt: u8, n: usize, collide: &[u8]) -> u64 {
    let ahead = collide
        .iter()
        .filter(|&&r| string_loads_into(rt, n, r))
        .map(|&r| 4 * ((usize::from(r) + 32 - usize::from(rt)) % 32))
        .min()
        .unwrap_or(0);
    ahead.min(n) as u64
}

/// `lswi` / `lswx` core: read `n` bytes from `base` and pack
/// MSB-first four-per-register into successive GPRs starting at
/// `rt_start`, wrapping at r31 -> r0. Zero-length is a no-op.
///
/// A fault part way leaves the register that it reaches unchanged, and
/// keeps the registers ahead of it. When `base` is not word-aligned and
/// the reached register takes four bytes, the register just ahead of it
/// keeps only the bytes that [`cut_register`] gives.
///
/// [CBE-Handbook p:253 s:9.5.8] An lswi or lswx operand in caching-inhibited storage takes the alignment interrupt.
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
pub(super) fn string_load(
    state: &mut PpuState,
    port: &mut LoadPort<'_, '_>,
    rt_start: usize,
    base: u64,
    n: usize,
) -> ExecuteVerdict {
    let inhibited = port.inhibited(base, n as u64);
    for (i, first) in (0..n).step_by(4).enumerate() {
        match load_string_register(port, base, first..n.min(first + 4), n, inhibited) {
            Ok(value) => state.set_gpr((rt_start + i) % 32, value),
            Err(verdict) => {
                cut_register_ahead(state, rt_start, i, n - first, base);
                return verdict;
            }
        }
    }
    ExecuteVerdict::Continue
}

/// The value of the register that takes the bytes `span` of the `n`-byte
/// load string at `base`. `inhibited` says whether the operand reaches
/// caching-inhibited storage.
///
/// # Errors
///
/// Returns the verdict of the first byte that refuses its load.
fn load_string_register(
    port: &mut LoadPort<'_, '_>,
    base: u64,
    span: std::ops::Range<usize>,
    n: usize,
    inhibited: bool,
) -> Result<u64, ExecuteVerdict> {
    let mut value = 0u64;
    for (byte, j) in span.enumerate() {
        let at = base.wrapping_add(j as u64);
        if inhibited && port.inhibited(at, 1) {
            return Err(port.inhibited_load(at, (n - j) as u64));
        }
        let loaded = load_ze(port, at, Width::B1).map_err(ExecuteVerdict::MemFault)?;
        value |= loaded << ((3 - byte) * 8);
    }
    Ok(value)
}

/// Cuts the register just ahead of register `i` of the load string from
/// `base`, when register `i` faults with `left` bytes of the string still to
/// load. Nothing changes for the first register, or when register `i` takes
/// fewer than four bytes.
#[inline]
fn cut_register_ahead(state: &mut PpuState, rt_start: usize, i: usize, left: usize, base: u64) {
    if i == 0 || left < 4 {
        return;
    }
    let ahead = (rt_start + i - 1) % 32;
    state.set_gpr(ahead, cut_register(state.gpr[ahead], base));
}

/// What a register that holds `value` keeps when the next register of its
/// load string from `base` faults: the bytes up to and including the first
/// byte of the second aligned word that the register takes bytes from, and
/// zeros after them. A register that takes its bytes from one aligned word
/// keeps all of them.
///
/// Facts: `topic:hw.ppu_load_store.loads_before_fault`.
fn cut_register(value: u64, base: u64) -> u64 {
    let lost = (base & 3).saturating_sub(1);
    value & (u64::MAX << (8 * lost))
}

/// `stswi` / `stswx` core: store `n` bytes from `base`, extracting
/// MSB-first four-per-register from successive GPRs starting at
/// `rs_start` and wrapping at r31 -> r0. The address and capacity
/// checks run before the first byte goes to the buffer, so neither a
/// fault nor a `BufferFull` leaves part of the string staged.
pub(super) fn string_store(
    state: &mut PpuState,
    region_views: &[cellgov_mem::RegionView<'_>],
    store_buf: &mut StoreBuffer,
    rs_start: usize,
    base: u64,
    n: usize,
) -> ExecuteVerdict {
    if n == 0 {
        return ExecuteVerdict::Continue;
    }
    for i in 0..n {
        if let Err(e) = check_store(region_views, base.wrapping_add(i as u64), 1) {
            return ExecuteVerdict::StoreFault(e);
        }
    }
    if !store_buf.has_capacity_for(n) {
        return ExecuteVerdict::BufferFull;
    }
    let mut reg = rs_start % 32;
    let mut byte_idx = 0usize;
    for i in 0..n {
        let shift = (3 - byte_idx) * 8;
        let byte = ((state.gpr[reg] >> shift) & 0xFF) as u8;
        let v = buffer_store(
            store_buf,
            region_views,
            base.wrapping_add(i as u64),
            1,
            byte as u64,
        );
        debug_assert!(
            v != ExecuteVerdict::BufferFull,
            "string-store byte failed after capacity pre-check"
        );
        if v != ExecuteVerdict::Continue {
            return v;
        }
        byte_idx += 1;
        if byte_idx == 4 {
            byte_idx = 0;
            reg = (reg + 1) % 32;
        }
    }
    ExecuteVerdict::Continue
}
