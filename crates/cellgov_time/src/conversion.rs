//! Conversions between guest ticks, time-base ticks, SPU cycles, and units of elapsed time.

use cellgov_ps3_abi::hw::ppu::CELL_PPU_TIMEBASE_HZ;
use cellgov_ps3_abi::hw::spu_issue::SPU_CYCLES_PER_TB_TICK;

/// Guest ticks per time-base tick.
pub const TICKS_PER_TB_TICK: u64 = SPU_CYCLES_PER_TB_TICK;

/// Guest ticks per simulated second.
pub const TICKS_PER_SECOND: u64 = TICKS_PER_TB_TICK * CELL_PPU_TIMEBASE_HZ;

/// Guest ticks per simulated microsecond.
pub const TICKS_PER_USEC: u64 = TICKS_PER_SECOND / 1_000_000;

const _: () = assert!(TICKS_PER_SECOND == 3_192_000_000);
const _: () = assert!(TICKS_PER_USEC * 1_000_000 == TICKS_PER_SECOND);

// One guest tick is 125/399 nanoseconds.
const NSEC_NUM: u64 = 125;
const NSEC_DEN: u64 = 399;

const _: () = assert!(TICKS_PER_SECOND / NSEC_DEN * NSEC_NUM == 1_000_000_000);

/// Converts guest ticks to the time-base count, rounded down.
#[inline]
pub const fn ticks_to_tb(ticks: u64) -> u64 {
    ticks / TICKS_PER_TB_TICK
}

/// Returns the least number of guest ticks that covers `tb_num / tb_den` time-base ticks.
///
/// Returns `u64::MAX` if the denominator is zero or the result exceeds the tick range.
#[inline]
pub const fn tb_to_ticks(tb_num: u64, tb_den: u64) -> u64 {
    if tb_den == 0 {
        return u64::MAX;
    }
    let num = tb_num as u128 * TICKS_PER_TB_TICK as u128;
    let ticks = num.div_ceil(tb_den as u128);
    if ticks > u64::MAX as u128 {
        u64::MAX
    } else {
        ticks as u64
    }
}

/// Converts SPU cycles to guest ticks at one tick per cycle.
#[inline]
pub const fn spu_cycles_to_ticks(cycles: u64) -> u64 {
    cycles
}

/// Converts nanoseconds to guest ticks, with rounding down and saturation at `u64::MAX`.
///
/// To preserve fractional ticks across charges, convert the total elapsed nanoseconds from a fixed start.
#[inline]
pub const fn nsec_to_ticks(nsec: u64) -> u64 {
    let ticks = (nsec as u128 * NSEC_DEN as u128) / NSEC_NUM as u128;
    if ticks > u64::MAX as u128 {
        u64::MAX
    } else {
        ticks as u64
    }
}

/// Converts microseconds to guest ticks with saturation at `u64::MAX`.
#[inline]
pub const fn usec_to_ticks(usec: u64) -> u64 {
    usec.saturating_mul(TICKS_PER_USEC)
}

/// Convert a guest-tick count to whole nanoseconds, rounded down.
#[inline]
pub const fn ticks_to_nsec(ticks: u64) -> u64 {
    ((ticks as u128 * NSEC_NUM as u128) / NSEC_DEN as u128) as u64
}

/// Splits guest ticks into elapsed seconds and a nanosecond remainder.
///
/// The `sys_time_get_current_time` handler writes the pair through its output pointers.
/// The nanosecond remainder rounds down to a value in `0..=999_999_999`.
#[inline]
pub const fn ticks_to_sec_nsec(ticks: u64) -> (u64, u64) {
    let sec = ticks / TICKS_PER_SECOND;
    let nsec = ticks_to_nsec(ticks % TICKS_PER_SECOND);
    (sec, nsec)
}

#[cfg(test)]
#[path = "tests/conversion_tests.rs"]
mod tests;
