//! Reads the PPU console probes' case tables and committed captures.
//! `tests/micro/support/common/cgov_cases.h` defines the frame for the two runs of each case.

mod frame;
mod table;

pub use frame::{capture, Capture, Run, RUN_BYTES};
pub use table::{
    parse_table, probe_dir, reference_profile, table, Case, CaseTableError, Reg, MEM_BASE_GPR,
    MEM_BYTES,
};
