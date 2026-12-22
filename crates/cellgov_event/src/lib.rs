//! Event identifiers and an [`OrderingKey`] for comparing events.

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

pub mod ids;
pub mod ordering;
pub mod priority;

pub use ids::{EventId, SequenceNumber, UnitId};
pub use ordering::OrderingKey;
pub use priority::PriorityClass;
