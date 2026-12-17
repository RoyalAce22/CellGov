//! The VMX latencies other than `vaddfp`'s, the VSCR moves, and the
//! microcode ROM's start cost, which every microcoded instruction pays.

/// The cycles before the first microword of a microcoded instruction
/// issues.
///
/// [CBE-Handbook p:724 s:A.1.2] a minimum of 11 cycles is required
/// before the first instruction is received from the microcode ROM.
pub const PPU_MICROCODE_ROM_CYCLES: u64 = 11;

/// The cycles from a vector load to a dependent instruction.
///
/// [CBE-Handbook p:740 s:A.3.2] vector loads: latency 2.
pub const PPU_VMX_LOAD_LATENCY_CYCLES: u64 = 2;

/// The cycles from a vector permute-class instruction to a dependent
/// instruction.
///
/// The permute class is:
///
/// - permute;
/// - pack and unpack;
/// - merge;
/// - splat.
///
/// [CBE-Handbook p:740 s:A.3.2] permute: latency 4.
pub const PPU_VMX_PERMUTE_LATENCY_CYCLES: u64 = 4;

/// The cycles from a simple vector operation to a dependent instruction.
///
/// The simple operations are:
///
/// - integer add;
/// - logical and select;
/// - rotate and shift;
/// - compare;
/// - minimum and maximum.
///
/// [CBE-Handbook p:741 s:A.3.2] simple: latency 4.
pub const PPU_VMX_SIMPLE_LATENCY_CYCLES: u64 = 4;

/// The cycles from an `mfvscr` to the cycle it completes, for a younger
/// `mfvscr` or floating-point store.
///
/// [CBE-Handbook p:742 s:A.3.2] Table A-8 gives `mfvscr` no latency.
///
/// In the `ppu_issue_vscr` capture a loop of one `mfvscr` takes 40.25
/// cycles per iteration. The next `mfvscr` waits at issue for the older one
/// to complete.
pub const PPU_MFVSCR_LATENCY_CYCLES: u64 = 40;

/// The cycles from an `mfvscr` to a dependent instruction.
///
/// [CBE-Handbook p:742 s:A.3.2] Table A-8 gives `mfvscr` no latency.
///
/// In the `ppu_issue_vscr` capture an `mfvscr v1` and a dependent
/// `vaddubm v2, v1, v1` take 44.31 cycles per iteration. The `vaddubm`
/// runs 23 cycles after the `mfvscr`, and the next `mfvscr` issues
/// [`PPU_MFVSCR_VSU_COMPLETE_CYCLES`] after it.
pub const PPU_MFVSCR_RESULT_CYCLES: u64 = 23;

/// The cycles from an `mfvscr` to the first younger instruction that can
/// issue.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// In the `ppu_issue_mfvscr_younger` capture an `mfvscr` and 32, 48 and
/// 64 independent `li` take 53.00, 70.92 and 86.17 cycles per iteration.
/// The `li` issue one per cycle, from about 20 cycles after the `mfvscr`.
pub const PPU_MFVSCR_YOUNGER_HOLD_CYCLES: u64 = 20;

/// The cycles from the cycle a vector-scalar op runs to the cycle it
/// completes, for a younger `mfvscr`.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// In the `ppu_issue_mfvscr_gap` capture an `mfvscr` alone takes 40.00
/// cycles per iteration. With an independent `fadd` it takes 41.00, and
/// with an independent `vaddubm` it takes 41.03. The younger op runs
/// [`PPU_MFVSCR_YOUNGER_HOLD_CYCLES`] after the `mfvscr`, and the next
/// `mfvscr` issues 21 cycles after it.
pub const PPU_MFVSCR_VSU_COMPLETE_CYCLES: u64 = 21;

/// The cycles from the cycle a fixed-point store issues to the cycle it
/// completes, for a younger `mfvscr`.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// In the `ppu_issue_store_drain_distance` capture an `mfvscr`, 16 `li`
/// and an `std`, `stw` or `stb` take 48.00 cycles per iteration, 8 more
/// than with no store. With 4 or 8 `li` after the `std` the loop still
/// takes 48.00; with 16 or 32 it costs what the `li` cost.
pub const PPU_MFVSCR_STORE_WAIT_CYCLES: u64 = 12;

/// The cycles from the cycle a vector store issues to the cycle it
/// completes, for a younger `mfvscr`.
///
/// In the `ppu_issue_store_drain_distance` capture an `mfvscr`, 16 `li`
/// and an `stvx` take 56.00 cycles per iteration. The model gives 56.
pub const PPU_MFVSCR_VECTOR_STORE_WAIT_CYCLES: u64 = 21;

/// The cycles from the cycle a floating-point store issues to the cycle
/// it completes, for a younger `mfvscr`.
///
/// In the `ppu_issue_store_drain_distance` capture an `mfvscr`, 16 `li`
/// and an `stfd`, `stfs` or `stfiwx` take 67.00 to 67.23 cycles an
/// iteration; the model gives 67. In the `ppu_issue_fp_store_vscr`
/// capture an `mfvscr`, 8, 16 or 32 `li` and an `stfd` take 59.05, 67.00
/// and 83.33.
pub const PPU_MFVSCR_FP_STORE_WAIT_CYCLES: u64 = 32;

/// The fewest cycles between two stores completing, for a younger
/// `mfvscr`. Stores complete in order.
pub const PPU_MFVSCR_STORE_GAP_CYCLES: u64 = 1;

/// The extra cycles a store takes to complete, for a younger `mfvscr`,
/// when it issues before the older store completes.
///
/// In the `ppu_issue_mfvscr_stores` capture an `mfvscr`, 16 `li` and 1,
/// 2, 3, 4, 5, 6 or 8 `std` to other doublewords take 48.00, 52.00,
/// 53.00, 54.26, 55.00, 56.00 and 58.00 cycles per iteration. The stores
/// issue one per cycle, and the last one completes 15 cycles after it
/// issues, against 12 for a store alone
/// ([`PPU_MFVSCR_STORE_WAIT_CYCLES`]).
pub const PPU_MFVSCR_QUEUED_STORE_CYCLES: u64 = 3;

/// The cycles a store takes to complete, for a younger `mfvscr`, in
/// addition to [`PPU_MFVSCR_QUEUED_STORE_CYCLES`], when it writes a
/// doubleword the older store wrote.
///
/// In the `ppu_issue_mfvscr_stores` capture an `mfvscr`, 16 `li` and two
/// `std` to one doubleword take 56.14 cycles per iteration, and two `stw`
/// to one doubleword 56.06. Two `std` to two doublewords take 52.00.
pub const PPU_MFVSCR_SAME_DOUBLEWORD_CYCLES: u64 = 4;

/// The cycles an `mtvscr` holds its unit, so the next `mtvscr` waits
/// that long.
///
/// [CBE-Handbook p:742 s:A.3.2] Table A-8 gives `mtvscr` no latency.
///
/// In the `ppu_issue_vscr` capture a loop of one `mtvscr` takes 42.54
/// cycles per iteration, and 42.23 with four `addi` after it.
pub const PPU_MTVSCR_HOLD_CYCLES: u64 = 42;

/// The cycles from an `mtvscr` to the first younger vector-scalar
/// instruction that can issue.
///
/// [CBE-Handbook p:742 s:A.3.2] After `mtvscr` issues, every younger vector-scalar instruction stalls until it completes.
///
/// In the `ppu_issue_vscr` capture an `mtvscr` and four independent
/// `vaddubm` take 63.40 cycles per iteration. The last `vaddubm`'s result
/// is ready seven cycles after the first one issues, so the fence takes
/// the other 56.
pub const PPU_MTVSCR_YOUNGER_VSU_CYCLES: u64 = 56;

/// The cycles from a vector reciprocal estimate to a dependent
/// instruction.
///
/// [CBE-Handbook p:742 s:A.3.2] `vrefp vrsqrtefp`: latency 14.
pub const PPU_VMX_ESTIMATE_LATENCY_CYCLES: u64 = 14;

/// The cycles from a vector multiply or multiply-sum to a dependent
/// instruction.
///
/// [CBE-Handbook p:743 s:A.3.2] complex: latency 9.
pub const PPU_VMX_COMPLEX_LATENCY_CYCLES: u64 = 9;
