//! Stores the subscriptions that guest device managers use to discover services.
//! CellGov assigns event IDs from zero. The kernel's own numbering is guest-visible and
//! unestablished.
//! Seeded pad-manager services use IDs outside the kernel ID table.

mod syscalls;
mod table;

pub(crate) use table::*;

#[cfg(test)]
#[path = "tests/config_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/config_lanes_tests.rs"]
mod config_lanes_tests;
