//! PS3, Cell and PowerPC ABI facts and their pure functions.
//!
//! - The crate holds no guest state.
//! - The crate does no I/O.
//! - The crate has no workspace dependencies.

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

pub mod codegen;
pub mod format;
pub mod hw;
pub mod lv1;
pub mod lv2;
pub mod nid;
pub mod sha1;

#[cfg(test)]
#[path = "tests/regenerate.rs"]
mod regenerate;

pub(crate) use nid::nid_module;
