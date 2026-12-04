//! AltiVec memory-store differential vector runs clean against the executor.

use super::super::vector_set_support::{check_covers_ops, check_each_case, check_vector_set};
use super::*;

#[test]
fn altivec_memory_store_vectors_pass_against_executor() {
    check_vector_set("AltiVec-memory store vectors", &cases());
}

#[test]
fn each_case_passes_through_assert_case() {
    check_each_case(&cases());
}

#[test]
fn vectors_cover_all_four_ops() {
    check_covers_ops(&cases(), &["stvebx_", "stvehx_", "stvewx_", "stvxl_"]);
}
