//! Memory dispatch: integer / atomic / vector / floating-point loads
//! and stores, plus `dcbz`. The scalar loads and stores decode to a
//! [`Scalar`] and run through one [`load`] and one [`store`]. Every
//! path shares the `load_ze` / `load_se` / `buffer_store` helpers and
//! the `LoadPort` from `memory_helpers`, so the reservation
//! clear-sweep and the read intent stay consistent across them.
//!
//! [`Scalar`]: scalar::Scalar
//! [`load`]: scalar::load
//! [`store`]: scalar::store

mod breakpoint;
mod execute;
mod helpers;
mod scalar;
mod string;

pub(crate) use breakpoint::breakpoint_fault;
pub(crate) use execute::execute;
pub use execute::gprs_kept_at_fault;
pub(in crate::exec) use execute::store_prechecked;
pub(crate) use execute::{invalid_form, loads_gprs_before_fault, InvalidForm};
pub(crate) use scalar::d_form_load;
pub(crate) use string::string_loads_into;

#[cfg(test)]
#[path = "tests/mem_tests.rs"]
mod tests;
