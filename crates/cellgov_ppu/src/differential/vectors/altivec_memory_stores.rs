//! Spec-derived vectors for the AltiVec-memory store family (`stvebx`,
//! `stvehx`, `stvewx`, `stvxl`).
//!
//! Symmetric to the load family at
//! [`super::altivec_memory_loads`]: element-indexed stores derive
//! the source byte / halfword / word from a fixed-position lane of
//! VS (selected by EA mod 16), and EA itself is aligned down to the
//! element size before the store. `stvxl` is identical to `stvx`;
//! the LRU "Last" hint is a cache directive CellGov ignores.

use super::super::InstructionCase;
use super::{memory_with, spec_case, state_with_ra_rb_vs, xform, zero_memory, BASE_ADDR};

/// Spec-derived cases for the entire AltiVec-memory store family.
pub fn cases() -> Vec<InstructionCase> {
    let mut v = Vec::new();
    v.extend(stvebx_cases());
    v.extend(stvehx_cases());
    v.extend(stvewx_cases());
    v.extend(stvxl_cases());
    v
}

/// One element store of `width` bytes from VS at each offset in
/// `labels`, into a zeroed 16-byte line. Each case expects the VS lane
/// at `EA & ~(width - 1)` in memory at that address, and zeros elsewhere.
fn element_store_cases(
    vs: u8,
    xo: u32,
    vs_pattern: u128,
    width: usize,
    labels: &[(u64, &'static str)],
    rationale: &'static str,
) -> Vec<InstructionCase> {
    let raw = xform(vs, 4, 5, xo);
    let vs_bytes = vs_pattern.to_be_bytes();
    labels
        .iter()
        .map(|&(ea_offset, label)| {
            let initial = state_with_ra_rb_vs(4, BASE_ADDR, 5, ea_offset, vs as usize, vs_pattern);
            let expected_state = initial.clone();
            let ea = (ea_offset as usize) & !(width - 1);
            let lane = ea & 0xF;
            let mut expected_bytes = vec![0u8; 16];
            expected_bytes[ea..ea + width].copy_from_slice(&vs_bytes[lane..lane + width]);
            spec_case(
                label,
                raw,
                initial,
                zero_memory(16),
                expected_state,
                memory_with(expected_bytes),
                rationale,
            )
        })
        .collect()
}

/// `stvebx`: byte at lane (EA & 0xF) of VS -> MEM(EA, 1).
///
/// [AltiVec-PEM p:6-29 s:6.2] stvebx VS, RA, RB.
fn stvebx_cases() -> Vec<InstructionCase> {
    element_store_cases(
        7,
        135,
        0x0011_2233_4455_6677_8899_AABB_CCDD_EEFF,
        1,
        &[
            (0, "stvebx_offset_0"),
            (1, "stvebx_offset_1"),
            (7, "stvebx_offset_7"),
            (15, "stvebx_offset_15"),
        ],
        "[AltiVec-PEM p:6-29 s:6.2] byte at VS lane (EA&0xF) -> MEM(EA, 1)",
    )
}

/// `stvehx`: halfword at lane (EA & 0xE) of VS -> MEM(EA & ~1, 2).
///
/// [AltiVec-PEM p:6-30 s:6.2] stvehx VS, RA, RB.
fn stvehx_cases() -> Vec<InstructionCase> {
    element_store_cases(
        8,
        167,
        0x1122_3344_5566_7788_99AA_BBCC_DDEE_FF00,
        2,
        &[
            (0, "stvehx_offset_0"),
            (2, "stvehx_offset_2"),
            (8, "stvehx_offset_8"),
            (14, "stvehx_offset_14"),
        ],
        "[AltiVec-PEM p:6-30 s:6.2] halfword at VS lane (EA&0xE) -> MEM(EA&~1, 2)",
    )
}

/// `stvewx`: word at lane (EA & 0xC) of VS -> MEM(EA & ~3, 4).
///
/// [AltiVec-PEM p:6-31 s:6.2] stvewx VS, RA, RB.
fn stvewx_cases() -> Vec<InstructionCase> {
    element_store_cases(
        9,
        199,
        0xDEAD_BEEF_CAFE_BABE_1234_5678_9ABC_DEF0,
        4,
        &[
            (0, "stvewx_offset_0"),
            (4, "stvewx_offset_4"),
            (8, "stvewx_offset_8"),
            (12, "stvewx_offset_12"),
        ],
        "[AltiVec-PEM p:6-31 s:6.2] word at VS lane (EA&0xC) -> MEM(EA&~3, 4)",
    )
}

/// `stvxl`: identical to stvx.
///
/// [AltiVec-PEM p:6-33 s:6.2] stvxl VS, RA, RB.
fn stvxl_cases() -> Vec<InstructionCase> {
    let raw = xform(10, 4, 5, 487);
    let vs_pattern: u128 = 0xFFEE_DDCC_BBAA_9988_7766_5544_3322_1100;
    let vs_bytes = vs_pattern.to_be_bytes();
    let initial = state_with_ra_rb_vs(4, BASE_ADDR, 5, 0, 10, vs_pattern);
    let expected_state = initial.clone();
    let mut expected_bytes = vec![0u8; 32];
    expected_bytes[..16].copy_from_slice(&vs_bytes);
    vec![spec_case(
        "stvxl_aligned_at_offset_0",
        raw,
        initial,
        zero_memory(32),
        expected_state,
        memory_with(expected_bytes),
        "[AltiVec-PEM p:6-33 s:6.2] stvxl: 16-byte aligned store; LRU hint ignored",
    )]
}

#[cfg(test)]
#[path = "tests/altivec_memory_stores_tests.rs"]
mod tests;
