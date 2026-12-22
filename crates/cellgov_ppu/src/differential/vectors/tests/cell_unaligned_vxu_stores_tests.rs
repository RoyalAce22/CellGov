//! Test vectors for the Cell-unaligned VXU stores, and an `stvlx` and `stvrx` pair that
//! stores a whole register across a 16-byte boundary.

use super::super::super::execute_into_memory;
use super::super::vector_set_support::{check_covers_ops, check_each_case, check_vector_set};
use super::*;

/// Run one store into `memory` with RA=BASE_ADDR, RB=`ea_offset`,
/// and VS holding `VS_PATTERN`; return the resulting memory image.
fn exec_store(raw: u32, vs_index: u8, ea_offset: u64, memory: Vec<u8>) -> Vec<u8> {
    let initial = state_with_ra_rb_vs(
        RA_IDX as usize,
        BASE_ADDR,
        RB_IDX as usize,
        ea_offset,
        vs_index as usize,
        VS_PATTERN,
    );
    execute_into_memory(raw, &initial, BASE_ADDR, memory)
}

#[test]
fn cell_unaligned_vxu_store_vectors_pass_against_executor() {
    check_vector_set("Cell-unaligned VXU store vectors", &cases());
}

#[test]
fn each_case_passes_through_assert_case() {
    check_each_case(&cases());
}

#[test]
fn vectors_cover_all_four_ops() {
    check_covers_ops(&cases(), &["stvlx_", "stvrx_", "stvlxl_", "stvrxl_"]);
}

#[test]
fn store_cases_expect_no_register_side_effects() {
    for case in cases() {
        assert_eq!(
            case.initial_state, case.expected_state,
            "'{}' expects a register change from a store",
            case.label
        );
    }
}

#[test]
fn stvlx_plus_stvrx_compose_into_full_unaligned_vector() {
    let vs_bytes = VS_PATTERN.to_be_bytes();

    // The two stores share a memory image. With EA=BASE+5, stvlx writes
    // VS[0..11] at [5..16]. With EA=BASE+21, stvrx writes VS[11..16] at [16..21].
    let mem = exec_store(
        xform(VS_IDX_STVLX, RA_IDX, RB_IDX, XO_STVLX),
        VS_IDX_STVLX,
        5,
        vec![0u8; 32],
    );
    let mem = exec_store(
        xform(VS_IDX_STVLX, RA_IDX, RB_IDX, XO_STVRX),
        VS_IDX_STVLX,
        5 + 16,
        mem,
    );

    assert_eq!(
        &mem[5..21],
        &vs_bytes[..],
        "composed pair did not reproduce the full vector"
    );
    assert!(mem[..5].iter().all(|&b| b == 0), "wrote below EA");
    assert!(mem[21..].iter().all(|&b| b == 0), "wrote past EA+16");
}

#[test]
fn last_variants_are_byte_identical_to_base() {
    for (xo_base, xo_last) in [(XO_STVLX, XO_STVLXL), (XO_STVRX, XO_STVRXL)] {
        for ea_offset in [0u64, 1, 5, 8, 15, 17, 31] {
            let mem_base = exec_store(
                xform(VS_IDX_STVLX, RA_IDX, RB_IDX, xo_base),
                VS_IDX_STVLX,
                ea_offset,
                vec![0u8; 48],
            );
            let mem_last = exec_store(
                xform(VS_IDX_STVLX, RA_IDX, RB_IDX, xo_last),
                VS_IDX_STVLX,
                ea_offset,
                vec![0u8; 48],
            );
            assert_eq!(
                mem_base, mem_last,
                "xo {xo_base} and {xo_last} diverged at offset {ea_offset}"
            );
        }
    }
}
