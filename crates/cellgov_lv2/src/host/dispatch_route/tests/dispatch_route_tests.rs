//! Raw-numbered syscall routing through `Lv2Host::dispatch`: TTY writes, time queries, mmapper memory arms, PRX module bookkeeping, and stub/unsupported fallbacks.

use cellgov_effects::Effect;

use cellgov_event::UnitId;

use cellgov_mem::ByteRange;

use cellgov_ps3_abi::lv2::errno;

use crate::dispatch::Lv2Dispatch;

use crate::host::test_support::FakeRuntime;

use crate::host::Lv2Host;

use crate::request::Lv2Request;

#[path = "assumed_results_tests.rs"]
mod assumed_results;
#[path = "route_io_time_tests.rs"]
mod io_time;
#[path = "route_memory_tests.rs"]
mod memory;
#[path = "route_mmapper_ext_tests.rs"]
mod mmapper_ext;
#[path = "no_such_syscall_tests.rs"]
mod no_such_syscall;
#[path = "outcome_tests.rs"]
mod outcome;
#[path = "route_process_spu_tests.rs"]
mod process_spu;
#[path = "route_prx_tests.rs"]
mod prx;
#[path = "prx_console_tests.rs"]
mod prx_console;
#[path = "prx_module_id_by_name_tests.rs"]
mod prx_module_id_by_name;
#[path = "prx_module_list_fill_tests.rs"]
mod prx_module_list_fill;
#[path = "prx_states_console_tests.rs"]
mod prx_states_console;
#[path = "route_stub_tests.rs"]
mod stub;
#[path = "syscall_bound_console_tests.rs"]
mod syscall_bound_console;
#[path = "route_thread_start_tests.rs"]
mod thread_start;
#[path = "unsupported_arg_width_tests.rs"]
mod unsupported_arg_width;
