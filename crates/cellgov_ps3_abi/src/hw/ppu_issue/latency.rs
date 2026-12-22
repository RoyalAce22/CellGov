//! The time-base ratio, the fetch cost of a branch, and the add, multiply,
//! divide and floating-point latencies of the `ppu_issue_timing` capture.
//! The other unit latencies sit in the pipeline and vector modules.

/// PPE core cycles per time-base tick.
///
/// The time base runs at 79.8 MHz, so the core clock is 3.192 GHz. At
/// this ratio three loops of the `ppu_issue_timing` capture read whole
/// cycles to half a percent: the empty `bdnz` loop, eight independent
/// `addi` and eight dependent L1 loads.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The time base`.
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
/// The value comes from the `ppu_issue_timing` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `Fetch`.
pub const PPU_NOT_TAKEN_BRANCH_FETCH_CYCLES: u64 = 4;

/// The cycles from a fixed-point `add` to a dependent one.
pub const PPU_FX_LATENCY_CYCLES: u64 = 2;

/// The cycles from a `mulld` to a dependent one, and the cycles the
/// multiply holds the fixed-point unit.
///
/// The value is the console's, from the `ppu_issue_timing` capture.
///
/// [CBE-Handbook p:718 s:A.1.2] `mulld mulhd mulhdu mulldo`: latency 15;
/// the FXU stalls 15 cycles after issue.
pub const PPU_MULLD_LATENCY_CYCLES: u64 = 14;

/// The cycles a dependent instruction waits for a divide beyond the
/// handbook's formula for the divide.
///
/// A dependent instruction refetches while the divide runs. The value
/// comes from the `ppu_issue_timing` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The fixed-point unit`.
pub const PPU_DIVIDE_REFETCH_CYCLES: u64 = 10;

/// The cycles from a double-precision `fadd` or `fmadd` to a dependent one.
pub const PPU_FP_LATENCY_CYCLES: u64 = 10;

/// The cycles from a `vaddfp` to a dependent one.
pub const PPU_VMX_FLOAT_LATENCY_CYCLES: u64 = 12;
