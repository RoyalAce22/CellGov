//! Guest ticks order visible events, budgets limit step progress, and epochs number commit batches.
//! They are separate types with no implicit conversion between them. Only an [`InstructionCost`]
//! converts to [`GuestTicks`].

#![cfg_attr(test, allow(clippy::unwrap_used))]
#![cfg_attr(
    not(test),
    forbid(
        clippy::disallowed_methods,
        clippy::disallowed_macros,
        clippy::print_stdout,
        clippy::print_stderr,
        clippy::dbg_macro
    )
)]

pub mod budget;
mod conversion;
pub mod epoch;
pub mod ticks;

pub use budget::{Budget, Consume, InstructionCost};
pub use conversion::{
    nsec_to_ticks, spu_cycles_to_ticks, tb_to_ticks, ticks_to_nsec, ticks_to_sec_nsec, ticks_to_tb,
    usec_to_ticks, TICKS_PER_SECOND, TICKS_PER_TB_TICK, TICKS_PER_USEC,
};
pub use epoch::Epoch;
pub use ticks::GuestTicks;

pub use cellgov_ps3_abi::hw::ppu::CELL_PPU_TIMEBASE_HZ;
