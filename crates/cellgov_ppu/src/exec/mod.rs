//! PPU instruction dispatch: sends each [`crate::instruction::PpuInstruction`]
//! to its unit submodule, which changes [`crate::state::PpuState`]
//! and stages memory [`cellgov_effects::Effect`]s. A syscall leaves
//! through [`ExecuteVerdict::Syscall`].
//!
//! The `mem` module runs the vector loads and stores (`lvx`, `lvlx`,
//! `lvrx`, `stvx`), so that all loads and stores share one
//! store-buffer forward path.

mod alu;
mod branch;
mod cr;
mod dispatch;
mod fault;
mod mem;
mod memory_helpers;
mod super_insn;
mod vec;
mod verdict;

#[cfg(test)]
#[path = "tests/test_support.rs"]
mod test_support;

#[cfg(test)]
#[path = "tests/exec_runner.rs"]
mod exec_runner;

#[cfg(test)]
#[path = "tests/exec_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/fault_leaves_state_tests.rs"]
mod fault_leaves_state_tests;

#[cfg(test)]
#[path = "tests/data_breakpoint_tests.rs"]
mod data_breakpoint_tests;

#[cfg(test)]
#[path = "tests/vrsave_exec_tests.rs"]
mod vrsave_exec_tests;

#[cfg(test)]
#[path = "tests/vrsave_console_tests.rs"]
mod vrsave_console_tests;

#[cfg(test)]
#[path = "tests/cache_block_tests.rs"]
mod cache_block_tests;

#[cfg(test)]
#[path = "tests/cache_block_console_tests.rs"]
mod cache_block_console_tests;

#[cfg(test)]
#[path = "tests/popcntb_console_tests.rs"]
mod popcntb_console_tests;

#[cfg(test)]
#[path = "tests/top_byte_tests.rs"]
mod top_byte_tests;

#[cfg(test)]
#[path = "tests/inhibited_span_tests.rs"]
mod inhibited_span_tests;

pub use dispatch::{execute, note_unit_use_at_fault};
pub use fault::{PpuFault, PpuInterrupt, ProgramCause};
pub(crate) use mem::d_form_load;
pub use mem::gprs_kept_at_fault;
pub(crate) use mem::string_loads_into;
pub(crate) use mem::{invalid_form, loads_gprs_before_fault, InvalidForm};
pub(crate) use memory_helpers::{caching_inhibited, view_holding_all};
pub(crate) use vec::vx_executes;
pub use verdict::ExecuteVerdict;
