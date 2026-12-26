//! Supervisor state: the registers and the privileged forms that the
//! console's own LV2 kernel runs with MSR\[PR\] = 0.

mod breakpoint;
mod exec;
mod facility;
mod state;

pub use breakpoint::DataBreakpoint;
pub(crate) use exec::{execute, moves_decrementer, reserved_spr_move};
pub(crate) use facility::unavailable;
pub use state::{SlbEntry, SupervisorState};

#[cfg(test)]
#[path = "tests/exec_tests.rs"]
mod exec_tests;

#[cfg(test)]
#[path = "tests/bp_vr_tests.rs"]
mod bp_vr_tests;

#[cfg(test)]
#[path = "tests/hypervisor_spr_tests.rs"]
mod hypervisor_spr_tests;

#[cfg(test)]
#[path = "tests/pir_tests.rs"]
mod pir_tests;

#[cfg(test)]
#[path = "tests/reserved_spr_tests.rs"]
mod reserved_spr_tests;

#[cfg(test)]
#[path = "tests/facility_tests.rs"]
mod facility_tests;

#[cfg(test)]
#[path = "tests/mtmsr_trace_tests.rs"]
mod mtmsr_trace_tests;

#[cfg(test)]
#[path = "tests/msr_endian_tests.rs"]
mod msr_endian_tests;
