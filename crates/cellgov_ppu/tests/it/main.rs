//! The integration tests of `cellgov_ppu`, one module per subject, linked as
//! one test binary so each profile links the crate's dependencies once.

mod console_cases;
mod console_lv1_sc_reservation;
mod console_lv1_sc_return_priority;
mod console_lv1_sc_return_registers;
mod console_lv1_sc_title_thread;
mod console_lv1_sc_unit_events;
mod console_lv1_sc_unit_use;
mod console_lv2_external_return_srr1;
mod console_lv2_external_srr1;
mod console_lv2_span_shm_buffers;
mod console_lv2_time_out_read_only;
mod console_ppu_addc_xer;
mod console_ppu_alignment;
mod console_ppu_branch_keeps_fpr_vr;
mod console_ppu_code_call_raw_spu;
mod console_ppu_code_patch;
mod console_ppu_cond_branch_forms;
mod console_ppu_cr_spr_moves;
mod console_ppu_ctrl_fixed;
mod console_ppu_ctrl_threads;
mod console_ppu_divw_quotient;
mod console_ppu_entry_state;
mod console_ppu_exception_seen;
mod console_ppu_exception_seen_collision;
mod console_ppu_fault_unit_bits;
mod console_ppu_fixed_point;
mod console_ppu_float_edges;
mod console_ppu_fp_ops;
mod console_ppu_fused_compare_bc;
mod console_ppu_int_edges;
mod console_ppu_int_loads_stores;
#[path = "issue/console_ppu_issue_address_forms.rs"]
mod console_ppu_issue_address_forms;
#[path = "issue/console_ppu_issue_alias_line.rs"]
mod console_ppu_issue_alias_line;
#[path = "issue/console_ppu_issue_barrier_forms.rs"]
mod console_ppu_issue_barrier_forms;
#[path = "issue/console_ppu_issue_barrier_multiple.rs"]
mod console_ppu_issue_barrier_multiple;
#[path = "issue/console_ppu_issue_barrier_smt.rs"]
mod console_ppu_issue_barrier_smt;
#[path = "issue/console_ppu_issue_chain.rs"]
mod console_ppu_issue_chain;
#[path = "issue/console_ppu_issue_cross_class.rs"]
mod console_ppu_issue_cross_class;
#[path = "issue/console_ppu_issue_dcbf_miss_barrier_gap.rs"]
mod console_ppu_issue_dcbf_miss_barrier_gap;
#[path = "issue/console_ppu_issue_dcbf_miss_barrier_near.rs"]
mod console_ppu_issue_dcbf_miss_barrier_near;
#[path = "issue/console_ppu_issue_dcbf_miss_sync.rs"]
mod console_ppu_issue_dcbf_miss_sync;
#[path = "issue/console_ppu_issue_derat_access.rs"]
mod console_ppu_issue_derat_access;
#[path = "issue/console_ppu_issue_derat_cacheops.rs"]
mod console_ppu_issue_derat_cacheops;
#[path = "issue/console_ppu_issue_derat_cross.rs"]
mod console_ppu_issue_derat_cross;
#[path = "issue/console_ppu_issue_derat_inhibited.rs"]
mod console_ppu_issue_derat_inhibited;
#[path = "issue/console_ppu_issue_derat_memory.rs"]
mod console_ppu_issue_derat_memory;
#[path = "issue/console_ppu_issue_derat_shared.rs"]
mod console_ppu_issue_derat_shared;
#[path = "issue/console_ppu_issue_derat_store_drain.rs"]
mod console_ppu_issue_derat_store_drain;
#[path = "issue/console_ppu_issue_divide_forms.rs"]
mod console_ppu_issue_divide_forms;
#[path = "issue/console_ppu_issue_divide_overflow.rs"]
mod console_ppu_issue_divide_overflow;
#[path = "issue/console_ppu_issue_divide_window_forms.rs"]
mod console_ppu_issue_divide_window_forms;
#[path = "issue/console_ppu_issue_eieio_load_split.rs"]
mod console_ppu_issue_eieio_load_split;
#[path = "issue/console_ppu_issue_fdiv_sibling_forms.rs"]
mod console_ppu_issue_fdiv_sibling_forms;
#[path = "issue/console_ppu_issue_fdiv_window.rs"]
mod console_ppu_issue_fdiv_window;
#[path = "issue/console_ppu_issue_flush_miss_machines.rs"]
mod console_ppu_issue_flush_miss_machines;
#[path = "issue/console_ppu_issue_fp_store_barrier.rs"]
mod console_ppu_issue_fp_store_barrier;
#[path = "issue/console_ppu_issue_fp_store_drain.rs"]
mod console_ppu_issue_fp_store_drain;
#[path = "issue/vscr/console_ppu_issue_fp_store_vscr.rs"]
mod console_ppu_issue_fp_store_vscr;
#[path = "issue/console_ppu_issue_layout.rs"]
mod console_ppu_issue_layout;
#[path = "issue/console_ppu_issue_lha_place.rs"]
mod console_ppu_issue_lha_place;
#[path = "issue/console_ppu_issue_lhs_distance.rs"]
mod console_ppu_issue_lhs_distance;
#[path = "issue/console_ppu_issue_line_cross.rs"]
mod console_ppu_issue_line_cross;
#[path = "issue/console_ppu_issue_line_cross_waits.rs"]
mod console_ppu_issue_line_cross_waits;
#[path = "issue/console_ppu_issue_load_cross_hold.rs"]
mod console_ppu_issue_load_cross_hold;
#[path = "issue/console_ppu_issue_load_cross_machines.rs"]
mod console_ppu_issue_load_cross_machines;
#[path = "issue/console_ppu_issue_load_hit_store.rs"]
mod console_ppu_issue_load_hit_store;
#[path = "issue/console_ppu_issue_load_hit_store_sibling.rs"]
mod console_ppu_issue_load_hit_store_sibling;
#[path = "issue/console_ppu_issue_load_miss_machines.rs"]
mod console_ppu_issue_load_miss_machines;
#[path = "issue/console_ppu_issue_load_set_reload.rs"]
mod console_ppu_issue_load_set_reload;
#[path = "issue/console_ppu_issue_loop_shape.rs"]
mod console_ppu_issue_loop_shape;
#[path = "issue/console_ppu_issue_mffs_align.rs"]
mod console_ppu_issue_mffs_align;
#[path = "issue/console_ppu_issue_mffs_far.rs"]
mod console_ppu_issue_mffs_far;
#[path = "issue/console_ppu_issue_mffs_gap.rs"]
mod console_ppu_issue_mffs_gap;
#[path = "issue/console_ppu_issue_mffs_odd_target.rs"]
mod console_ppu_issue_mffs_odd_target;
#[path = "issue/console_ppu_issue_mffs_stfd.rs"]
mod console_ppu_issue_mffs_stfd;
#[path = "issue/console_ppu_issue_mffs_younger.rs"]
mod console_ppu_issue_mffs_younger;
#[path = "issue/console_ppu_issue_mftb.rs"]
mod console_ppu_issue_mftb;
#[path = "issue/vscr/console_ppu_issue_mfvscr_gap.rs"]
mod console_ppu_issue_mfvscr_gap;
#[path = "issue/vscr/console_ppu_issue_mfvscr_lsu_waw.rs"]
mod console_ppu_issue_mfvscr_lsu_waw;
#[path = "issue/vscr/console_ppu_issue_mfvscr_place.rs"]
mod console_ppu_issue_mfvscr_place;
#[path = "issue/vscr/console_ppu_issue_mfvscr_runs.rs"]
mod console_ppu_issue_mfvscr_runs;
#[path = "issue/vscr/console_ppu_issue_mfvscr_stores.rs"]
mod console_ppu_issue_mfvscr_stores;
#[path = "issue/vscr/console_ppu_issue_mfvscr_younger.rs"]
mod console_ppu_issue_mfvscr_younger;
#[path = "issue/console_ppu_issue_mfxer.rs"]
mod console_ppu_issue_mfxer;
#[path = "issue/console_ppu_issue_miss.rs"]
mod console_ppu_issue_miss;
#[path = "issue/console_ppu_issue_miss_chain.rs"]
mod console_ppu_issue_miss_chain;
#[path = "issue/console_ppu_issue_miss_sibling.rs"]
mod console_ppu_issue_miss_sibling;
#[path = "issue/console_ppu_issue_mix_switch.rs"]
mod console_ppu_issue_mix_switch;
#[path = "issue/console_ppu_issue_multiple.rs"]
mod console_ppu_issue_multiple;
#[path = "issue/console_ppu_issue_multiple_pair_addi.rs"]
mod console_ppu_issue_multiple_pair_addi;
#[path = "issue/console_ppu_issue_multiply.rs"]
mod console_ppu_issue_multiply;
#[path = "issue/console_ppu_issue_page_cross_alias.rs"]
mod console_ppu_issue_page_cross_alias;
#[path = "issue/console_ppu_issue_priority.rs"]
mod console_ppu_issue_priority;
#[path = "issue/console_ppu_issue_quickened_forms.rs"]
mod console_ppu_issue_quickened_forms;
#[path = "issue/console_ppu_issue_range_registers.rs"]
mod console_ppu_issue_range_registers;
#[path = "issue/console_ppu_issue_reload_return.rs"]
mod console_ppu_issue_reload_return;
#[path = "issue/console_ppu_issue_sector_cross.rs"]
mod console_ppu_issue_sector_cross;
#[path = "issue/console_ppu_issue_sector_cross_stdu.rs"]
mod console_ppu_issue_sector_cross_stdu;
#[path = "issue/console_ppu_issue_sector_cross_store.rs"]
mod console_ppu_issue_sector_cross_store;
#[path = "issue/console_ppu_issue_sector_cross_store_dforms.rs"]
mod console_ppu_issue_sector_cross_store_dforms;
#[path = "issue/console_ppu_issue_sector_cross_store_forms.rs"]
mod console_ppu_issue_sector_cross_store_forms;
#[path = "issue/console_ppu_issue_sector_cross_store_width.rs"]
mod console_ppu_issue_sector_cross_store_width;
#[path = "issue/console_ppu_issue_sector_cross_stwu_follow.rs"]
mod console_ppu_issue_sector_cross_stwu_follow;
#[path = "issue/console_ppu_issue_set_retention.rs"]
mod console_ppu_issue_set_retention;
#[path = "issue/console_ppu_issue_shared.rs"]
mod console_ppu_issue_shared;
#[path = "issue/console_ppu_issue_shared_machines.rs"]
mod console_ppu_issue_shared_machines;
#[path = "issue/console_ppu_issue_sibling_rate.rs"]
mod console_ppu_issue_sibling_rate;
#[path = "issue/console_ppu_issue_smt.rs"]
mod console_ppu_issue_smt;
#[path = "issue/console_ppu_issue_stall_kinds.rs"]
mod console_ppu_issue_stall_kinds;
#[path = "issue/console_ppu_issue_stall_pending.rs"]
mod console_ppu_issue_stall_pending;
#[path = "issue/console_ppu_issue_stall_release.rs"]
mod console_ppu_issue_stall_release;
#[path = "issue/console_ppu_issue_stmw_barrier_words.rs"]
mod console_ppu_issue_stmw_barrier_words;
#[path = "issue/console_ppu_issue_stmw_words.rs"]
mod console_ppu_issue_stmw_words;
#[path = "issue/console_ppu_issue_store_class_barrier_kind.rs"]
mod console_ppu_issue_store_class_barrier_kind;
#[path = "issue/console_ppu_issue_store_class_fill_gap.rs"]
mod console_ppu_issue_store_class_fill_gap;
#[path = "issue/console_ppu_issue_store_class_flush_count.rs"]
mod console_ppu_issue_store_class_flush_count;
#[path = "issue/console_ppu_issue_store_class_flush_gap.rs"]
mod console_ppu_issue_store_class_flush_gap;
#[path = "issue/console_ppu_issue_store_class_lockstep.rs"]
mod console_ppu_issue_store_class_lockstep;
#[path = "issue/console_ppu_issue_store_class_queue.rs"]
mod console_ppu_issue_store_class_queue;
#[path = "issue/console_ppu_issue_store_class_race.rs"]
mod console_ppu_issue_store_class_race;
#[path = "issue/console_ppu_issue_store_class_sep.rs"]
mod console_ppu_issue_store_class_sep;
#[path = "issue/console_ppu_issue_store_cross_machines.rs"]
mod console_ppu_issue_store_cross_machines;
#[path = "issue/console_ppu_issue_store_data_wait.rs"]
mod console_ppu_issue_store_data_wait;
#[path = "issue/console_ppu_issue_store_drain_distance.rs"]
mod console_ppu_issue_store_drain_distance;
#[path = "issue/console_ppu_issue_store_gather_hit.rs"]
mod console_ppu_issue_store_gather_hit;
#[path = "issue/console_ppu_issue_store_miss_barriers.rs"]
mod console_ppu_issue_store_miss_barriers;
#[path = "issue/console_ppu_issue_store_miss_eieio.rs"]
mod console_ppu_issue_store_miss_eieio;
#[path = "issue/console_ppu_issue_store_miss_machines.rs"]
mod console_ppu_issue_store_miss_machines;
#[path = "issue/console_ppu_issue_store_queue_drain.rs"]
mod console_ppu_issue_store_queue_drain;
#[path = "issue/console_ppu_issue_store_queue_full.rs"]
mod console_ppu_issue_store_queue_full;
#[path = "issue/console_ppu_issue_sync_sibling.rs"]
mod console_ppu_issue_sync_sibling;
#[path = "issue/console_ppu_issue_timing.rs"]
mod console_ppu_issue_timing;
#[path = "issue/touch/console_ppu_issue_touch_again.rs"]
mod console_ppu_issue_touch_again;
#[path = "issue/touch/console_ppu_issue_touch_block_load.rs"]
mod console_ppu_issue_touch_block_load;
#[path = "issue/touch/console_ppu_issue_touch_flush.rs"]
mod console_ppu_issue_touch_flush;
#[path = "issue/touch/console_ppu_issue_touch_forms.rs"]
mod console_ppu_issue_touch_forms;
#[path = "issue/touch/console_ppu_issue_touch_hit_count.rs"]
mod console_ppu_issue_touch_hit_count;
#[path = "issue/touch/console_ppu_issue_touch_hit_distance.rs"]
mod console_ppu_issue_touch_hit_distance;
#[path = "issue/touch/console_ppu_issue_touch_inhibited.rs"]
mod console_ppu_issue_touch_inhibited;
#[path = "issue/touch/console_ppu_issue_touch_kill_entry.rs"]
mod console_ppu_issue_touch_kill_entry;
#[path = "issue/touch/console_ppu_issue_touch_load_wait.rs"]
mod console_ppu_issue_touch_load_wait;
#[path = "issue/touch/console_ppu_issue_touch_miss_wait.rs"]
mod console_ppu_issue_touch_miss_wait;
#[path = "issue/touch/console_ppu_issue_touch_page.rs"]
mod console_ppu_issue_touch_page;
#[path = "issue/touch/console_ppu_issue_touch_queue.rs"]
mod console_ppu_issue_touch_queue;
#[path = "issue/touch/console_ppu_issue_touch_reload.rs"]
mod console_ppu_issue_touch_reload;
#[path = "issue/touch/console_ppu_issue_touch_revisit.rs"]
mod console_ppu_issue_touch_revisit;
#[path = "issue/touch/console_ppu_issue_touch_revisit_lines.rs"]
mod console_ppu_issue_touch_revisit_lines;
#[path = "issue/touch/console_ppu_issue_touch_run.rs"]
mod console_ppu_issue_touch_run;
#[path = "issue/touch/console_ppu_issue_touch_run_distance.rs"]
mod console_ppu_issue_touch_run_distance;
#[path = "issue/touch/console_ppu_issue_touch_run_loads.rs"]
mod console_ppu_issue_touch_run_loads;
#[path = "issue/touch/console_ppu_issue_touch_set_forms.rs"]
mod console_ppu_issue_touch_set_forms;
#[path = "issue/touch/console_ppu_issue_touch_set_hit_wait.rs"]
mod console_ppu_issue_touch_set_hit_wait;
#[path = "issue/touch/console_ppu_issue_touch_set_holds.rs"]
mod console_ppu_issue_touch_set_holds;
#[path = "issue/touch/console_ppu_issue_touch_set_pressure.rs"]
mod console_ppu_issue_touch_set_pressure;
#[path = "issue/touch/console_ppu_issue_touch_set_run.rs"]
mod console_ppu_issue_touch_set_run;
#[path = "issue/touch/console_ppu_issue_touch_set_run_memory.rs"]
mod console_ppu_issue_touch_set_run_memory;
#[path = "issue/touch/console_ppu_issue_touch_set_split.rs"]
mod console_ppu_issue_touch_set_split;
#[path = "issue/touch/console_ppu_issue_touch_sibling_limit.rs"]
mod console_ppu_issue_touch_sibling_limit;
#[path = "issue/touch/console_ppu_issue_touch_turn.rs"]
mod console_ppu_issue_touch_turn;
#[path = "issue/console_ppu_issue_units.rs"]
mod console_ppu_issue_units;
#[path = "issue/console_ppu_issue_victim_choice.rs"]
mod console_ppu_issue_victim_choice;
#[path = "issue/console_ppu_issue_victim_hit.rs"]
mod console_ppu_issue_victim_hit;
#[path = "issue/console_ppu_issue_victim_layout.rs"]
mod console_ppu_issue_victim_layout;
#[path = "issue/console_ppu_issue_viq_depth.rs"]
mod console_ppu_issue_viq_depth;
#[path = "issue/console_ppu_issue_viq_layout.rs"]
mod console_ppu_issue_viq_layout;
#[path = "issue/console_ppu_issue_viq_spaced.rs"]
mod console_ppu_issue_viq_spaced;
#[path = "issue/vscr/console_ppu_issue_vscr.rs"]
mod console_ppu_issue_vscr;
#[path = "issue/vscr/console_ppu_issue_vscr_elem.rs"]
mod console_ppu_issue_vscr_elem;
#[path = "issue/vscr/console_ppu_issue_vscr_fdiv.rs"]
mod console_ppu_issue_vscr_fdiv;
#[path = "issue/vscr/console_ppu_issue_vscr_lhs.rs"]
mod console_ppu_issue_vscr_lhs;
#[path = "issue/vscr/console_ppu_issue_vscr_mem.rs"]
mod console_ppu_issue_vscr_mem;
#[path = "issue/vscr/console_ppu_issue_vscr_mem_forms.rs"]
mod console_ppu_issue_vscr_mem_forms;
#[path = "issue/vscr/console_ppu_issue_vscr_miss.rs"]
mod console_ppu_issue_vscr_miss;
#[path = "issue/vscr/console_ppu_issue_vscr_queue.rs"]
mod console_ppu_issue_vscr_queue;
#[path = "issue/vscr/console_ppu_issue_vscr_queue_depth.rs"]
mod console_ppu_issue_vscr_queue_depth;
#[path = "issue/vscr/console_ppu_issue_vscr_smt.rs"]
mod console_ppu_issue_vscr_smt;
#[path = "issue/vscr/console_ppu_issue_vscr_smt_depth.rs"]
mod console_ppu_issue_vscr_smt_depth;
#[path = "issue/vscr/console_ppu_issue_vscr_smt_drain.rs"]
mod console_ppu_issue_vscr_smt_drain;
#[path = "issue/vscr/console_ppu_issue_vscr_smt_lsu.rs"]
mod console_ppu_issue_vscr_smt_lsu;
#[path = "issue/vscr/console_ppu_issue_vscr_smt_runs.rs"]
mod console_ppu_issue_vscr_smt_runs;
#[path = "issue/vscr/console_ppu_issue_vscr_smt_runs_wide.rs"]
mod console_ppu_issue_vscr_smt_runs_wide;
mod console_ppu_lazy_unit_switch;
mod console_ppu_lswx_zero_count;
#[path = "lv2/console_ppu_lv2_allocate_flags.rs"]
mod console_ppu_lv2_allocate_flags;
#[path = "lv2/console_ppu_lv2_call_arg_refusals.rs"]
mod console_ppu_lv2_call_arg_refusals;
#[path = "lv2/console_ppu_lv2_call_contended.rs"]
mod console_ppu_lv2_call_contended;
#[path = "lv2/console_ppu_lv2_call_cost.rs"]
mod console_ppu_lv2_call_cost;
#[path = "lv2/console_ppu_lv2_call_heavy.rs"]
mod console_ppu_lv2_call_heavy;
#[path = "lv2/console_ppu_lv2_call_lifecycle.rs"]
mod console_ppu_lv2_call_lifecycle;
#[path = "lv2/console_ppu_lv2_call_live_errors.rs"]
mod console_ppu_lv2_call_live_errors;
#[path = "lv2/console_ppu_lv2_call_paths.rs"]
mod console_ppu_lv2_call_paths;
#[path = "lv2/console_ppu_lv2_call_preempted_forms.rs"]
mod console_ppu_lv2_call_preempted_forms;
#[path = "lv2/console_ppu_lv2_call_refusals.rs"]
mod console_ppu_lv2_call_refusals;
#[path = "lv2/console_ppu_lv2_call_sibling.rs"]
mod console_ppu_lv2_call_sibling;
#[path = "lv2/console_ppu_lv2_call_sizes.rs"]
mod console_ppu_lv2_call_sizes;
#[path = "lv2/console_ppu_lv2_call_untimed.rs"]
mod console_ppu_lv2_call_untimed;
#[path = "lv2/console_ppu_lv2_call_wait_ends.rs"]
mod console_ppu_lv2_call_wait_ends;
mod console_ppu_may_trap;
mod console_ppu_mcrfs_ox;
mod console_ppu_msr_le_readback;
mod console_ppu_mulhwu_high_bit;
mod console_ppu_ocrf_fxm;
mod console_ppu_quadword;
mod console_ppu_quickened_cmpd;
mod console_ppu_quickened_lis;
mod console_ppu_reservation_lv2;
mod console_ppu_rsx_local;
mod console_ppu_sc_reserved_bits;
mod console_ppu_sc_reserved_bits_kernel;
mod console_ppu_shm_alias;
mod console_ppu_span_shm_maps;
mod console_ppu_spu_reserved_loads;
mod console_ppu_storage;
mod console_ppu_string_word_slots;
mod console_ppu_supervisor_problem_state;
mod console_ppu_sync_l3;
mod console_ppu_synced_code_store;
mod console_ppu_timebase_reads;
mod console_ppu_trap_immediate;
mod console_ppu_user_msr;
#[path = "vector/console_ppu_vadd_sub_sat.rs"]
mod console_ppu_vadd_sub_sat;
#[path = "vector/console_ppu_vcmp_int_record.rs"]
mod console_ppu_vcmp_int_record;
#[path = "vector/console_ppu_vfp_addsub.rs"]
mod console_ppu_vfp_addsub;
#[path = "vector/console_ppu_vfp_compare.rs"]
mod console_ppu_vfp_compare;
#[path = "vector/console_ppu_vfp_convert.rs"]
mod console_ppu_vfp_convert;
#[path = "vector/console_ppu_vfp_convert_frac.rs"]
mod console_ppu_vfp_convert_frac;
#[path = "vector/console_ppu_vfp_madd.rs"]
mod console_ppu_vfp_madd;
#[path = "vector/console_ppu_vfp_madd_tiny.rs"]
mod console_ppu_vfp_madd_tiny;
#[path = "vector/console_ppu_vfp_maxmin.rs"]
mod console_ppu_vfp_maxmin;
#[path = "vector/console_ppu_vfp_rfi.rs"]
mod console_ppu_vfp_rfi;
#[path = "vector/console_ppu_vfp_rfi_more.rs"]
mod console_ppu_vfp_rfi_more;
#[path = "vector/console_ppu_vminmax_avg.rs"]
mod console_ppu_vminmax_avg;
#[path = "vector/console_ppu_vmul_add_sum.rs"]
mod console_ppu_vmul_add_sum;
#[path = "vector/console_ppu_vmul_even_odd.rs"]
mod console_ppu_vmul_even_odd;
#[path = "vector/console_ppu_vmx.rs"]
mod console_ppu_vmx;
#[path = "vector/console_ppu_vmx_float.rs"]
mod console_ppu_vmx_float;
#[path = "vector/console_ppu_vmx_float_policy.rs"]
mod console_ppu_vmx_float_policy;
#[path = "vector/console_ppu_vmx_gap_edges.rs"]
mod console_ppu_vmx_gap_edges;
#[path = "vector/console_ppu_vmx_int.rs"]
mod console_ppu_vmx_int;
#[path = "vector/console_ppu_vmx_int_edges.rs"]
mod console_ppu_vmx_int_edges;
#[path = "vector/console_ppu_vpack.rs"]
mod console_ppu_vpack;
#[path = "vector/console_ppu_vrotate_shift.rs"]
mod console_ppu_vrotate_shift;
#[path = "vector/console_ppu_vshift_whole.rs"]
mod console_ppu_vshift_whole;
#[path = "vector/console_ppu_vsplat_vsrab.rs"]
mod console_ppu_vsplat_vsrab;
#[path = "vector/console_ppu_vsub_carry.rs"]
mod console_ppu_vsub_carry;
#[path = "vector/console_ppu_vsum_across.rs"]
mod console_ppu_vsum_across;
#[path = "vector/console_ppu_vunpack.rs"]
mod console_ppu_vunpack;
mod console_spu_raw_window_span;
mod ppe_sibling_grid_commute;
mod ppu_unsynced_code_fetch;
mod reloc_addr16_lo_ds;
mod reloc_addr64;
mod reloc_rel24;
mod snapshot_shadow_independence;
mod span_harness;
mod sprx_error_coverage;
