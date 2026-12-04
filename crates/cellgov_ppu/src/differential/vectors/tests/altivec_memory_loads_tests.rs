//! AltiVec memory-load differential vector runs clean against the executor.

use super::super::vector_set_support::{check_covers_ops, check_each_case, check_vector_set};
use super::*;

#[test]
fn altivec_memory_load_vectors_pass_against_executor() {
    check_vector_set("AltiVec-memory load vectors", &cases());
}

#[test]
fn each_case_passes_through_assert_case() {
    check_each_case(&cases());
}

#[test]
fn vectors_cover_all_six_ops() {
    check_covers_ops(
        &cases(),
        &["lvsl_", "lvsr_", "lvebx_", "lvehx_", "lvewx_", "lvxl_"],
    );
}
