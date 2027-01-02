//! Bounds the ELF words that control can enter without a direct branch or fall-through.
//! [`indirect_entries`] includes aliases that the scan admits for 32-bit and real-mode branches.
//! [`crate::caller_census`] uses the bound to stop paths at potential entries.
//!
//! - An extra entry is safe: it can only leave a site unresolved.
//! - A missing entry is a defect: it can let the scan resolve a site on a path that it does not
//!   model.
//! - A flow that drops a constant of a GPR, LR or CTR must mark the register as lost. Two known
//!   defects break this rule: a store and load pair, and a call, can each move a dropped
//!   constant without its mark.
//! - The bound names the addresses in the file bytes, the constants that the code builds and the
//!   entries of relative jump tables. It holds no address that the code computes in another way,
//!   such as from a value that it loads at run time.

mod bound;
mod cells;
mod constants;
mod counted;
mod ctr_flow;
mod escape;
mod fp_vector;
mod join_flow;
mod lost;
mod msr_bits;
mod progression;
mod reach;
mod real_mode;
mod slot_set;
mod srr_restore;
mod stack_access;
mod stack_ref;
mod toc;

pub(crate) use bound::{
    indirect_entries, seam_windows, FileSegment, IndirectBound, LostOrigins, JUMP_TABLE_LIMIT,
};
pub(crate) use real_mode::real_mode_entries;

// The test modules take these names from this module's scope.
#[cfg(test)]
use std::collections::BTreeSet;

#[cfg(test)]
use cellgov_ps3_abi::format::elf::ppc64_function_descriptor as descriptor;
#[cfg(test)]
use cellgov_ps3_abi::hw::ppu_supervisor::{MSR_SF, SPR_SRR0, SPR_SRR1};

#[cfg(test)]
use crate::caller_census::CallerScanError;
#[cfg(test)]
use crate::hypercall_cfg::{Code, CodeSegment};
#[cfg(test)]
use crate::instruction::PpuInstruction;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_partial_constant_tests.rs"]
mod partial_constant_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_toc_tests.rs"]
mod toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_path_end_tests.rs"]
mod path_end_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_function_toc_tests.rs"]
mod function_toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_toc_candidate_tests.rs"]
mod toc_candidate_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_rfid_low_word_tests.rs"]
mod rfid_low_word_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_lost_srr_tests.rs"]
mod lost_srr_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_join_drop_tests.rs"]
mod join_drop_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_reach_tests.rs"]
mod reach_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_byte_load_tests.rs"]
mod byte_load_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_cells_console_tests.rs"]
mod cells_console_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_fp_vector_console_tests.rs"]
mod fp_vector_console_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_srr_carry_tests.rs"]
mod srr_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_real_rfid_lost_tests.rs"]
mod real_rfid_lost_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_mode32_direct_tests.rs"]
mod mode32_direct_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_hsrr_carry_tests.rs"]
mod hsrr_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_carry_order_tests.rs"]
mod carry_order_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_ctr_flow_return_tests.rs"]
mod ctr_flow_return_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_enter_toc_tests.rs"]
mod enter_toc_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_mode32_alias_tests.rs"]
mod mode32_alias_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_join_marks_tests.rs"]
mod join_marks_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_join_stepped_slots_tests.rs"]
mod join_stepped_slots_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_hsrr_interrupt_carry_tests.rs"]
mod hsrr_interrupt_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_srr_interrupt_carry_tests.rs"]
mod srr_interrupt_carry_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_segment_fall_through_tests.rs"]
mod segment_fall_through_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_real_mode32_tests.rs"]
mod real_mode32_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_seam_tests.rs"]
mod seam_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_counted_shape_tests.rs"]
mod counted_shape_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_hypercall_lr_tests.rs"]
mod hypercall_lr_tests;

#[cfg(test)]
#[path = "../tests/indirect_entry/indirect_entry_hypercall_lr_console_tests.rs"]
mod hypercall_lr_console_tests;
