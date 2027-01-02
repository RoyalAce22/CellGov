//! The PPU execution unit: its state, the batch loop, address
//! translation, interrupt delivery, the hypercall yield, fetch-run
//! tracking, fault rollback, and the `ExecutionUnit` impl.

mod batch;
mod code_events;
mod exec_unit;
mod fault;
mod fetch;
mod hypercall;
mod interrupt;
mod load_probe;
mod mfc_translation;
mod ppu_unit;
mod translation;

pub use mfc_translation::translate_mfc_address;
pub use ppu_unit::{PpuExecutionUnit, PpuSnapshot};

#[cfg(test)]
#[path = "tests/ppu_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "tests/reference_support.rs"]
mod reference_support;

#[cfg(test)]
#[path = "tests/break_pc_tests.rs"]
mod break_pc_tests;

#[cfg(test)]
#[path = "tests/batch_fault_tests.rs"]
mod batch_fault_tests;

#[cfg(test)]
#[path = "tests/tap_tests.rs"]
mod tap_tests;

#[cfg(test)]
#[path = "tests/clock_read_tests.rs"]
mod clock_read_tests;

#[cfg(test)]
#[path = "tests/translation_tests.rs"]
mod translation_tests;

#[cfg(test)]
#[path = "tests/effective_wrap_tests.rs"]
mod effective_wrap_tests;

#[cfg(test)]
#[path = "tests/translated_fetch_run_tests.rs"]
mod translated_fetch_run_tests;

#[cfg(test)]
#[path = "tests/reference_change_tests.rs"]
mod reference_change_tests;

#[cfg(test)]
#[path = "tests/probe_reference_tests.rs"]
mod probe_reference_tests;

#[cfg(test)]
#[path = "tests/inhibited_vector_edge_reference_tests.rs"]
mod inhibited_vector_edge_reference_tests;

#[cfg(test)]
#[path = "tests/inhibited_store_reference_tests.rs"]
mod inhibited_store_reference_tests;

#[cfg(test)]
#[path = "tests/crossing_store_change_tests.rs"]
mod crossing_store_change_tests;

#[cfg(test)]
#[path = "tests/ended_batch_inhibited_store_tests.rs"]
mod ended_batch_inhibited_store_tests;

#[cfg(test)]
#[path = "tests/entry_write_range_tests.rs"]
mod entry_write_range_tests;

#[cfg(test)]
#[path = "tests/time_base_tests.rs"]
mod time_base_tests;

#[cfg(test)]
#[path = "tests/sibling_lead_tests.rs"]
mod sibling_lead_tests;

#[cfg(test)]
#[path = "tests/fused/fused_sibling_line_tests.rs"]
mod fused_sibling_line_tests;

#[cfg(test)]
#[path = "tests/barrier_tests.rs"]
mod barrier_tests;

#[cfg(test)]
#[path = "tests/window_access_tests.rs"]
mod window_access_tests;

#[cfg(test)]
#[path = "tests/window_gap_tests.rs"]
mod window_gap_tests;

#[cfg(test)]
#[path = "tests/window_fused_pair_tests.rs"]
mod window_fused_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_entry_tests.rs"]
mod fused_entry_tests;

#[cfg(test)]
#[path = "tests/fused/fused_resume_invalidation_tests.rs"]
mod fused_resume_invalidation_tests;

#[cfg(test)]
#[path = "tests/fused/fused_trace_hash_tests.rs"]
mod fused_trace_hash_tests;

#[cfg(test)]
#[path = "tests/top_of_address_space_tests.rs"]
mod top_of_address_space_tests;

#[cfg(test)]
#[path = "tests/sc_reserved_lev_tests.rs"]
mod sc_reserved_lev_tests;

#[cfg(test)]
#[path = "tests/sc_retirement_tests.rs"]
mod sc_retirement_tests;

#[cfg(test)]
#[path = "tests/smc_branch_patch_tests.rs"]
mod smc_branch_patch_tests;

#[cfg(test)]
#[path = "tests/fused/fused_entry_console_tests.rs"]
mod fused_entry_console_tests;

#[cfg(test)]
#[path = "tests/fault_prefix_tests.rs"]
mod fault_prefix_tests;

#[cfg(test)]
#[path = "tests/witness_fault_prefix_tests.rs"]
mod witness_fault_prefix_tests;

#[cfg(test)]
#[path = "tests/fused/fused_refusal_tests.rs"]
mod fused_refusal_tests;

#[cfg(test)]
#[path = "tests/fused/fused_std_pair_region_end_tests.rs"]
mod fused_std_pair_region_end_tests;

#[cfg(test)]
#[path = "tests/fused/fused_lis_entry_tests.rs"]
mod fused_lis_entry_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ld_pair_tests.rs"]
mod fused_ld_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ld_provisional_tests.rs"]
mod fused_ld_provisional_tests;

#[cfg(test)]
#[path = "tests/fused/fused_lbzu_cmpwi_tests.rs"]
mod fused_lbzu_cmpwi_tests;

#[cfg(test)]
#[path = "tests/fused/fused_extsw_blr_tests.rs"]
mod fused_extsw_blr_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ldu_pair_tests.rs"]
mod fused_ldu_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_cmpd_nor_tests.rs"]
mod fused_cmpd_nor_tests;

#[cfg(test)]
#[path = "tests/fused/fused_addi_bc_tests.rs"]
mod fused_addi_bc_tests;

#[cfg(test)]
#[path = "tests/fused/fused_cmp_bc_self_tests.rs"]
mod fused_cmp_bc_self_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ld_rlwinm_tests.rs"]
mod fused_ld_rlwinm_tests;

#[cfg(test)]
#[path = "tests/fused/fused_lwz_pair_tests.rs"]
mod fused_lwz_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_or_rlwinm_tests.rs"]
mod fused_or_rlwinm_tests;

#[cfg(test)]
#[path = "tests/fused/fused_std_lwz_tests.rs"]
mod fused_std_lwz_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ld_any_tests.rs"]
mod fused_ld_any_tests;

#[cfg(test)]
#[path = "tests/fused/fused_or_b_tests.rs"]
mod fused_or_b_tests;

#[cfg(test)]
#[path = "tests/fused/fused_lbz_pair_tests.rs"]
mod fused_lbz_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_mtlr_addi_tests.rs"]
mod fused_mtlr_addi_tests;

#[cfg(test)]
#[path = "tests/fused/fused_rldicl_pair_tests.rs"]
mod fused_rldicl_pair_tests;

#[cfg(test)]
#[path = "tests/fused/fused_ori_and_tests.rs"]
mod fused_ori_and_tests;

#[cfg(test)]
#[path = "tests/fused/fused_multi_form_tests.rs"]
mod fused_multi_form_tests;

#[cfg(test)]
#[path = "tests/fused/lbz_lbz_console_tests.rs"]
mod lbz_lbz_console_tests;

#[cfg(test)]
#[path = "tests/fused/mtlr_addi_console_tests.rs"]
mod mtlr_addi_console_tests;

#[cfg(test)]
#[path = "tests/fused/rldicl_rldicl_console_tests.rs"]
mod rldicl_rldicl_console_tests;

#[cfg(test)]
#[path = "tests/fused/ori_and_console_tests.rs"]
mod ori_and_console_tests;

#[cfg(test)]
#[path = "tests/fused/std_lwz_console_tests.rs"]
mod std_lwz_console_tests;

#[cfg(test)]
#[path = "tests/fused/ld_ld_console_tests.rs"]
mod ld_ld_console_tests;

#[cfg(test)]
#[path = "tests/fused/ld_any_console_tests.rs"]
mod ld_any_console_tests;

#[cfg(test)]
#[path = "tests/fused/lwz_lwz_console_tests.rs"]
mod lwz_lwz_console_tests;

#[cfg(test)]
#[path = "tests/fused/ld_rlwinm_console_tests.rs"]
mod ld_rlwinm_console_tests;

#[cfg(test)]
#[path = "tests/fused/ldu_ldu_console_tests.rs"]
mod ldu_ldu_console_tests;

#[cfg(test)]
#[path = "tests/fused/lbzu_cmpwi_console_tests.rs"]
mod lbzu_cmpwi_console_tests;

#[cfg(test)]
#[path = "tests/fused/lis_ori_console_tests.rs"]
mod lis_ori_console_tests;

#[cfg(test)]
#[path = "tests/fused/or_add_console_tests.rs"]
mod or_add_console_tests;

#[cfg(test)]
#[path = "tests/fused/or_rlwinm_console_tests.rs"]
mod or_rlwinm_console_tests;

#[cfg(test)]
#[path = "tests/fused/cmpd_nor_console_tests.rs"]
mod cmpd_nor_console_tests;

#[cfg(test)]
#[path = "tests/fused/addi_bc_console_tests.rs"]
mod addi_bc_console_tests;

#[cfg(test)]
#[path = "tests/fused/multi_form_reg_console_tests.rs"]
mod multi_form_reg_console_tests;

#[cfg(test)]
#[path = "tests/fused/multi_form_load_console_tests.rs"]
mod multi_form_load_console_tests;

#[cfg(test)]
#[path = "tests/store_fault_tests.rs"]
mod store_fault_tests;

#[cfg(test)]
#[path = "tests/operand_profile_tests.rs"]
mod operand_profile_tests;

#[cfg(test)]
#[path = "tests/load_probe_tests.rs"]
mod load_probe_tests;

#[cfg(test)]
#[path = "tests/interrupt/interrupt_record_tests.rs"]
mod interrupt_record_tests;

#[cfg(test)]
#[path = "tests/fetch_attribute_tests.rs"]
mod fetch_attribute_tests;

#[cfg(test)]
#[path = "tests/fetch_region_tests.rs"]
mod fetch_region_tests;

#[cfg(test)]
#[path = "tests/synced_code_store_tests.rs"]
mod synced_code_store_tests;

#[cfg(test)]
#[path = "tests/committed_code_write_tests.rs"]
mod committed_code_write_tests;

#[cfg(test)]
#[path = "tests/code_write_record_tests.rs"]
mod code_write_record_tests;

#[cfg(test)]
#[path = "tests/snapshot_restore_tests.rs"]
mod snapshot_restore_tests;

#[cfg(test)]
#[path = "tests/code_event_tests.rs"]
mod code_event_tests;

#[cfg(test)]
#[path = "tests/code_event_atomic_tests.rs"]
mod code_event_atomic_tests;

#[cfg(test)]
#[path = "tests/initial_real_mode_unit_tests.rs"]
mod initial_real_mode_unit_tests;
