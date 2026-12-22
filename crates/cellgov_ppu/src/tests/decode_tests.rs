//! Raw-word decoder dispatch: encoding recognition and named rejection.

// The explicit zero shifts mark reserved or unset fields in the encoding fixtures.
#![allow(clippy::identity_op)]

use super::*;

#[path = "decode_branch_sc_tests.rs"]
mod branch_sc;
#[path = "decode_family_tests.rs"]
mod families;
#[path = "decode_gap_tests.rs"]
mod gaps;
#[path = "decode_quadword_tests.rs"]
mod quadword;
#[path = "decode_round_trip_tests.rs"]
mod round_trip;
#[path = "decode_scalar_tests.rs"]
mod scalar;
#[path = "decode_spr_cr_tests.rs"]
mod spr_cr;
#[path = "decode_table_support.rs"]
mod table;
