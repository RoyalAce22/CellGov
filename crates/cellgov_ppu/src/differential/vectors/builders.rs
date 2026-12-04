//! State, memory and case builders the vectors generators share.

use super::super::{InstructionCase, MemorySnapshot, OracleSource, PpuStateSnapshot};
use cellgov_ps3_abi::hw::ppu::GPR_COUNT;

/// Guest address of byte 0 of every vector memory snapshot.
pub(super) const BASE_ADDR: u64 = 0x4000;

/// Encode an X-form primary-31 instruction `(rt/rs/vt/vs, ra, rb, xo)`.
pub(super) fn xform(reg: u8, ra: u8, rb: u8, xo: u32) -> u32 {
    debug_assert!(
        xo < (1 << 10),
        "xo {xo} exceeds 10-bit X-form extended opcode field"
    );
    (31u32 << 26)
        | ((reg as u32 & 0x1F) << 21)
        | ((ra as u32 & 0x1F) << 16)
        | ((rb as u32 & 0x1F) << 11)
        | ((xo & 0x3FF) << 1)
}

/// Memory snapshot of `bytes` at [`BASE_ADDR`].
pub(super) fn memory_with(bytes: Vec<u8>) -> MemorySnapshot {
    MemorySnapshot {
        base: BASE_ADDR,
        bytes,
    }
}

/// `len` zero bytes at [`BASE_ADDR`].
pub(super) fn zero_memory(len: usize) -> MemorySnapshot {
    memory_with(vec![0u8; len])
}

/// `len` zero bytes at [`BASE_ADDR`] with `payload` copied in at `offset`.
pub(super) fn padded(offset: usize, payload: &[u8], total_len: usize) -> MemorySnapshot {
    let mut bytes = vec![0u8; total_len];
    bytes[offset..offset + payload.len()].copy_from_slice(payload);
    memory_with(bytes)
}

/// Zeroed state with one GPR pre-set to `value`.
pub(super) fn state_with_gpr(index: usize, value: u64) -> PpuStateSnapshot {
    debug_assert!(index < GPR_COUNT);
    let mut s = PpuStateSnapshot::zero();
    s.gpr[index] = value;
    s
}

/// Zeroed state with two GPRs pre-set.
pub(super) fn state_with_two_gprs(
    ra_index: usize,
    ra_value: u64,
    rb_index: usize,
    rb_value: u64,
) -> PpuStateSnapshot {
    debug_assert!(ra_index < GPR_COUNT && rb_index < GPR_COUNT);
    let mut s = PpuStateSnapshot::zero();
    s.gpr[ra_index] = ra_value;
    s.gpr[rb_index] = rb_value;
    s
}

/// Zeroed state with three GPRs pre-set.
pub(super) fn state_with_three_gprs(
    a: (usize, u64),
    b: (usize, u64),
    c: (usize, u64),
) -> PpuStateSnapshot {
    debug_assert!(a.0 < GPR_COUNT && b.0 < GPR_COUNT && c.0 < GPR_COUNT);
    let mut s = PpuStateSnapshot::zero();
    s.gpr[a.0] = a.1;
    s.gpr[b.0] = b.1;
    s.gpr[c.0] = c.1;
    s
}

/// Zeroed state with RA, RB and VS pre-set.
pub(super) fn state_with_ra_rb_vs(
    ra_index: usize,
    ra_value: u64,
    rb_index: usize,
    rb_value: u64,
    vs_index: usize,
    vs_value: u128,
) -> PpuStateSnapshot {
    let mut s = PpuStateSnapshot::zero();
    s.gpr[ra_index] = ra_value;
    s.gpr[rb_index] = rb_value;
    s.vr[vs_index] = vs_value;
    s
}

/// Case tagged [`OracleSource::Spec`].
pub(super) fn spec_case(
    label: impl Into<String>,
    raw: u32,
    initial_state: PpuStateSnapshot,
    initial_memory: MemorySnapshot,
    expected_state: PpuStateSnapshot,
    expected_memory: MemorySnapshot,
    rationale: &'static str,
) -> InstructionCase {
    InstructionCase {
        label: label.into(),
        initial_state,
        initial_memory,
        raw_instruction: raw,
        expected_state,
        expected_memory,
        source: OracleSource::Spec { rationale },
    }
}
