//! Byte-reverse load/store differential vector runs clean against the executor.

use super::super::vector_set_support::{check_each_case, check_vector_set};
use super::*;

#[test]
fn byte_reverse_vectors_pass_against_executor() {
    check_vector_set("byte-reverse vectors", &cases());
}

#[test]
fn each_case_passes_through_assert_case() {
    check_each_case(&cases());
}
