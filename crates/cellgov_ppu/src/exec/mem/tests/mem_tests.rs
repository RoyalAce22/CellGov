//! Memory-access execution: string loads/stores, store effects, and reservations.

use crate::exec::{ExecuteVerdict, PpuFault};
use crate::instruction::PpuInstruction;
use crate::state::PpuState;
use crate::store_buffer::StoreBuffer;
use cellgov_effects::Effect;

use crate::exec::execute;

use crate::exec::test_support::{exec_with_mem, uid};

use cellgov_event::UnitId;

use cellgov_sync::ReservedLine;

#[path = "mem_adjacent_views_tests.rs"]
mod adjacent_views;
#[path = "mem_alignment_tests.rs"]
mod alignment;
#[path = "mem_altivec_tests.rs"]
mod altivec;
#[path = "mem_atomic_tests.rs"]
mod atomics;
#[path = "mem_caching_inhibited_tests.rs"]
mod caching_inhibited;
#[path = "mem_change_bit_tests.rs"]
mod change_bit;
#[path = "mem_dcbz_console_tests.rs"]
mod dcbz_console;
#[path = "mem_dcbz_rsx_tests.rs"]
mod dcbz_rsx;
#[path = "mem_fault_case_tests.rs"]
mod fault_cases;
#[path = "mem_float_tests.rs"]
mod floats;
#[path = "mem_inhibited_hole_tests.rs"]
mod inhibited_hole;
#[path = "mem_inhibited_reach_tests.rs"]
mod inhibited_reach;
#[path = "mem_invalid_form_kept_gprs_tests.rs"]
mod invalid_form_kept_gprs;
#[path = "mem_invalid_form_loads_tests.rs"]
mod invalid_form_loads;
#[path = "mem_invalid_load_console_tests.rs"]
mod invalid_load_console;
#[path = "mem_l_form_tests.rs"]
mod l_form;
#[path = "mem_lmw_form_tests.rs"]
mod lmw_form;
#[path = "mem_load_wrap_tests.rs"]
mod load_wrap;
#[path = "mem_load_tests.rs"]
mod loads;
#[path = "mem_lve_lanes_console_tests.rs"]
mod lve_lanes_console;
#[path = "mem_read_intent_tests.rs"]
mod read_intent;
#[path = "mem_reservation_ea_tests.rs"]
mod reservation_ea;
#[path = "mem_reservation_edges_console_tests.rs"]
mod reservation_edges_console;
#[path = "mem_scalar_tests.rs"]
mod scalar;
#[path = "mem_store_conditional_unmapped_tests.rs"]
mod store_conditional_unmapped;
#[path = "mem_store_order_tests.rs"]
mod store_order;
#[path = "mem_store_tests.rs"]
mod stores;
#[path = "mem_string_form_tests.rs"]
mod string_form;
#[path = "mem_string_tests.rs"]
mod strings;
#[path = "test_support.rs"]
mod test_support;
#[path = "mem_witness_retry_tests.rs"]
mod witness_retry;
#[path = "mem_wrap_tests.rs"]
mod wrap;
