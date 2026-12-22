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
/// The next `mfvscr` waits at issue for the older one to complete. The
/// value comes from the `ppu_issue_vscr` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_LATENCY_CYCLES: u64 = 40;

/// The cycles from an `mfvscr` to a dependent instruction.
///
/// [CBE-Handbook p:742 s:A.3.2] Table A-8 gives `mfvscr` no latency.
///
/// The value comes from the `ppu_issue_vscr` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_RESULT_CYCLES: u64 = 23;

/// The cycles from an `mfvscr` to the first younger instruction that can
/// issue.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// The value comes from the `ppu_issue_mfvscr_younger` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_YOUNGER_HOLD_CYCLES: u64 = 20;

/// The cycles from the cycle a vector-scalar op runs to the cycle it
/// completes, for a younger `mfvscr`.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// The value comes from the `ppu_issue_mfvscr_gap` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_VSU_COMPLETE_CYCLES: u64 = 21;

/// The cycles from the cycle a fixed-point store issues to the cycle it
/// completes, for a younger `mfvscr`.
///
/// [CBE-Handbook p:742 s:A.3.2] `mfvscr` stalls at issue until every
/// older instruction completes.
///
/// The value comes from the `ppu_issue_store_drain_distance` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_STORE_WAIT_CYCLES: u64 = 12;

/// The cycles from the cycle a vector store issues to the cycle it
/// completes, for a younger `mfvscr`.
///
/// The value comes from the `ppu_issue_store_drain_distance` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_VECTOR_STORE_WAIT_CYCLES: u64 = 21;

/// The cycles from the cycle a floating-point store issues to the cycle
/// it completes, for a younger `mfvscr`.
///
/// The value comes from the `ppu_issue_store_drain_distance` and
/// `ppu_issue_fp_store_vscr` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_FP_STORE_WAIT_CYCLES: u64 = 32;

/// The fewest cycles between two stores completing, for a younger
/// `mfvscr`. Stores complete in order.
pub const PPU_MFVSCR_STORE_GAP_CYCLES: u64 = 1;

/// The extra cycles a store takes to complete, for a younger `mfvscr`,
/// when it issues before the older store completes.
///
/// The extra cycles add to the wait of the store's kind, which is
/// [`PPU_MFVSCR_STORE_WAIT_CYCLES`] for a fixed-point store. The value
/// comes from the `ppu_issue_mfvscr_stores` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_QUEUED_STORE_CYCLES: u64 = 3;

/// The cycles a store takes to complete, for a younger `mfvscr`, in
/// addition to [`PPU_MFVSCR_QUEUED_STORE_CYCLES`], when it writes a
/// doubleword the older store wrote.
///
/// The value comes from the `ppu_issue_mfvscr_stores` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MFVSCR_SAME_DOUBLEWORD_CYCLES: u64 = 4;

/// The cycles an `mtvscr` holds its unit, so the next `mtvscr` waits
/// that long.
///
/// [CBE-Handbook p:742 s:A.3.2] Table A-8 gives `mtvscr` no latency.
///
/// The value comes from the `ppu_issue_vscr` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
pub const PPU_MTVSCR_HOLD_CYCLES: u64 = 42;

/// The cycles from an `mtvscr` to the first younger vector-scalar
/// instruction that can issue.
///
/// [CBE-Handbook p:742 s:A.3.2] After `mtvscr` issues, every younger vector-scalar instruction stalls until it completes.
///
/// The value comes from the `ppu_issue_vscr` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The VSCR moves`.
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
