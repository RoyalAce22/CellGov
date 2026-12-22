//! Stores the subscriptions that guest device managers use to discover services.
//! Listeners keep their queue after the handle closes.
//! CellGov assigns event IDs from zero and keeps the seeded pad-manager services outside the kernel ID table.

mod syscalls;
mod table;

pub(crate) use table::*;

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/config_lanes_tests.rs"]
mod config_lanes_tests;
