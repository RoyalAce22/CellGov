//! Spec-derived vectors for the differential harness.
//!
//! Each generator returns the cases of one instruction family. The
//! expected post-state comes from the PowerPC and Cell specs, and the
//! [`super::OracleSource::Spec`] tag of each case carries its citation.
//! [McKeeman1998 p:101 s:Seeking an Oracle] A check that a result has
//! not changed proves nothing unless the result is known to be
//! correct, so the expected state comes from outside the executor.

pub mod altivec_memory_loads;
pub mod altivec_memory_stores;
mod builders;
pub mod byte_reverse;
pub mod cell_unaligned_vxu_stores;

#[cfg(test)]
#[path = "tests/vector_set_support.rs"]
mod vector_set_support;

use builders::{
    memory_with, padded, spec_case, state_with_gpr, state_with_ra_rb_vs, state_with_three_gprs,
    state_with_two_gprs, xform, zero_memory, BASE_ADDR,
};
