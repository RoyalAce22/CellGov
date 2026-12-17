//! The time-base ratio, the fetch cost of a branch, and the add, multiply,
//! divide and floating-point latencies of the `ppu_issue_timing` capture.
//! The other unit latencies sit in the pipeline and vector modules.

/// PPE core cycles per time-base tick.
///
/// At this ratio the fastest run of the empty `bdnz` loop reads 8.015
/// cycles per iteration, eight independent `addi` 12.04, and eight
/// dependent L1 loads 40.04: whole cycles to half a percent. A ratio of
/// 39 or 41 puts the empty loop at 7.8 or 8.2. The time base runs at
/// 79.8 MHz, so the core clock is 3.192 GHz.
pub const PPU_CYCLES_PER_TB_TICK: u64 = 40;

/// The cycles from the fetch that holds a predicted-taken branch to the
/// fetch at its target.
///
/// The empty `bdnz` loop measures it: one fetch per iteration.
///
/// [CBE-Handbook p:299 s:10.2.3] starting the fetch of a new sequential
/// stream after a predicted-taken branch requires eight cycles.
pub const PPU_TAKEN_BRANCH_FETCH_CYCLES: u64 = 8;

/// The cycles from the fetch that holds a predicted-not-taken branch to
/// the fetch of the instruction after it.
///
/// Eight compares, each with a `bne` that falls through, and the loop's
/// `bdnz` take 39.1 cycles per iteration: four cycles per branch, and the
/// eight of the loop branch.
pub const PPU_NOT_TAKEN_BRANCH_FETCH_CYCLES: u64 = 4;

/// The cycles from a fixed-point `add` to a dependent one.
pub const PPU_FX_LATENCY_CYCLES: u64 = 2;

/// The cycles from a `mulld` to a dependent one, and the cycles the
/// multiply holds the fixed-point unit.
///
/// The handbook gives 15; the console's dependent `mulld` takes 14.
///
/// [CBE-Handbook p:718 s:A.1.2] `mulld mulhd mulhdu mulldo`: latency 15;
/// the FXU stalls 15 cycles after issue.
pub const PPU_MULLD_LATENCY_CYCLES: u64 = 14;

/// The cycles a dependent instruction waits for a divide beyond the
/// handbook's formula for the divide.
///
/// The probe's dependent `divd` of a 33-bit dividend by 1 takes 48
/// cycles, and the formula gives 38: a dependent instruction refetches
/// while the divide runs.
pub const PPU_DIVIDE_REFETCH_CYCLES: u64 = 10;

/// The cycles from a double-precision `fadd` or `fmadd` to a dependent one.
pub const PPU_FP_LATENCY_CYCLES: u64 = 10;

/// The cycles from a `vaddfp` to a dependent one.
pub const PPU_VMX_FLOAT_LATENCY_CYCLES: u64 = 12;
