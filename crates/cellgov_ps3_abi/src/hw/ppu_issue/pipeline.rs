//! The PPE's fetch and issue terms: fetch, the integer and
//! floating-point units, special-purpose register moves and microcode.

use super::PPU_CYCLES_PER_TB_TICK;

/// The cycles between two fetches for one hardware thread.
///
/// [CBE-Handbook p:299 s:10.2.3] instruction fetching strictly
/// alternates between the two threads on successive cycles.
pub const PPU_FETCH_INTERVAL_CYCLES: u64 = 2;

/// The bytes one fetch reads: four instructions.
///
/// [CBE-Handbook p:135 s:6.1.3.2] the PPE can fetch up to four
/// instructions per cycle.
pub const PPU_FETCH_BYTES: u64 = 16;

/// The instructions a thread's fetch can run ahead of its issue.
///
/// The instruction buffer holds four instructions, and each of the seven
/// stages from the buffer's load to issue holds two.
///
/// [CBE-Handbook p:754 s:A.6.1] IB1 loads the instruction buffer and
/// IB2 unloads it.
///
/// [CBE-Handbook p:755 s:A.6.1] decode takes ID1 to ID3, and issue IS1
/// to IS2.
pub const PPU_FETCH_AHEAD_INSTRUCTIONS: u64 = 18;

/// The cycles from a compare to a dependent branch or CR operation.
///
/// [CBE-Handbook p:719 s:A.1.2] `cmpi cmp cmpli cmpl`: latency 1.
pub const PPU_COMPARE_LATENCY_CYCLES: u64 = 1;

/// The cycles from a branch-unit instruction to a dependent one.
///
/// The branch-unit instructions are:
///
/// - a branch's update of CTR or LR;
/// - a CR logical operation;
/// - a move to or from LR or CTR.
///
/// [CBE-Handbook p:715 s:A.1.2] `bc`: latency 1 (lr / ctr).
pub const PPU_BRANCH_UNIT_LATENCY_CYCLES: u64 = 1;

/// The latency of a `mulli`, and the cycles it holds the fixed-point unit.
///
/// The handbook gives 6; eight dependent `mulli` and their `bdnz` take
/// 65.8 cycles per iteration on the console.
///
/// [CBE-Handbook p:718 s:A.1.2] `mulli`: latency 6; the FXU stalls 6
/// cycles after issue.
pub const PPU_MULLI_LATENCY_CYCLES: u64 = 8;

/// The latency of a word multiply, and the cycles it holds the
/// fixed-point unit.
///
/// The handbook gives 9; eight dependent `mullw` and their `bdnz` take
/// 90.8 cycles per iteration on the console.
///
/// [CBE-Handbook p:718 s:A.1.2] `mullw mulhw mulhwu mullwo`: latency 9;
/// the FXU stalls 9 cycles after issue.
pub const PPU_MULLW_LATENCY_CYCLES: u64 = 11;

/// The fewest cycles a divide takes.
///
/// [CBE-Handbook p:718 s:A.1.2] word and doubleword minimum 10; an
/// overflow case completes in 10.
pub const PPU_DIVIDE_MIN_CYCLES: u64 = 10;

/// The most cycles a word divide takes.
///
/// [CBE-Handbook p:718 s:A.1.2] word maximum 38.
pub const PPU_DIVIDE_WORD_MAX_CYCLES: u64 = 38;

/// The most cycles a doubleword divide takes.
///
/// [CBE-Handbook p:718 s:A.1.2] doubleword maximum 70.
pub const PPU_DIVIDE_DOUBLEWORD_MAX_CYCLES: u64 = 70;

/// The cycles from a fixed-point load that hits the L1 to a dependent
/// fixed-point operation.
///
/// [CBE-Handbook p:716 s:A.1.2] 2-cycle latency for a load followed by
/// a dependent FXU operation.
pub const PPU_LOAD_FX_USE_CYCLES: u64 = 2;

/// The cycles from a floating-point load that hits the L1 to a
/// dependent floating-point instruction.
///
/// [CBE-Handbook p:720 s:A.1.2] `lfs lfsx lfd lfdx`: latency 1.
pub const PPU_FP_LOAD_LATENCY_CYCLES: u64 = 1;

/// The cycles from the cycle a floating-point store runs in the FPU to
/// the cycle its data reaches the store queue.
///
/// [CBE-Handbook p:720 s:A.1.2] `stfs stfsx stfd stfdx`: dispatched to
/// both the FPU and the LSU.
///
/// In the `ppu_issue_vscr_mem` and `ppu_issue_vscr_mem_forms` captures,
/// a loop of an `mtvscr` and an `stfd`, `stfs` or `stfiwx` takes 70.62 to
/// 71.34 cycles per iteration. That is 11.1 to 11.8 more than the 59.55
/// with an `stvx`. The `mtvscr` waits for the older FP store's data.
pub const PPU_FP_STORE_DATA_CYCLES: u64 = 13;

/// The cycles from the cycle a floating-point store runs in the FPU to
/// the cycle the store completes, for a drain that does not use the VSU.
///
/// In the `ppu_issue_fp_store_drain` capture, a `sync`, `lwsync`, `isync`
/// or `sc` after an `stfd` takes 19 to 23 cycles per iteration more than
/// after an `std`. An `mfvscr` takes 13 more.
pub const PPU_FP_STORE_COMPLETE_CYCLES: u64 = 24;

/// The own cycles a thread takes for each instruction beside a runnable
/// sibling; the sibling's divides stretch them.
///
/// [CBE-Handbook p:300 s:10.2.3] the threads take turns at dispatch, so a
/// thread beside a busy sibling dispatches every other cycle.
pub const PPU_SMT_OWN_ISSUE_CYCLES: u64 = 2;

/// The stages the VSU issue queue holds past IS2 behind a divide in
/// progress.
///
/// A stage holds one of:
/// - a VSU instruction that waits for the divide;
/// - the bubble of an instruction that does not use the VSU.
///
/// A VSU instruction past that count issues once the oldest stage leaves
/// the queue.
///
/// In the `ppu_issue_viq_depth` capture a sibling runs N dependent `fdiv`
/// and then 256 independent `addi` each round. Beside it a loop of 16
/// independent `addi` takes 34.5 to 35.5 cycles per iteration for N from 1
/// to 7, 40.1 for N = 8, 48.2 for 10 and 75.8 for 16. Past 7 each divide
/// adds about one divide latency to the sibling's round. One divide runs
/// and six wait in the queue. In the `ppu_issue_viq_spaced` capture an
/// `addi` after each `fdiv` takes a stage. The loop then slows from N = 5,
/// at 39.25 cycles per iteration, and by about 4.5 cycles for each divide
/// more.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at the VSU issue queue stalls
/// both threads only when it also stalls IS2. The queue's 2-stage buffer
/// takes up to four more instructions while VQ8 stalls.
///
/// [CBE-Handbook p:757 s:A.6.2] an issue cycle with no VSU instruction
/// sends a bubble down the queue, and the queue does not compress bubbles.
pub const PPU_VIQ_HELD_OPS: usize = 6;

/// The cycles a double-precision divide takes and holds the
/// floating-point unit.
///
/// [CBE-Handbook p:721 s:A.1.2] `fdiv fdivs` (IEEE): latency 74.
///
/// [CBE-Handbook p:754 s:A.5] no FPU instruction, loads and stores
/// included, issues after an `fdiv` or `fsqrt` until it completes.
pub const PPU_FDIV_CYCLES: u64 = 74;

/// The cycles a square root takes and holds the floating-point unit.
///
/// [CBE-Handbook p:721 s:A.1.2] `fsqrt fsqrts` (IEEE): latency 84.
pub const PPU_FSQRT_CYCLES: u64 = 84;

/// The cycles a recording floating-point instruction's CR field takes
/// beyond its result.
///
/// The handbook gives 17. Eight dependent `fadd.`, each of which writes
/// CR1 again, and their `bdnz` take 238.9 cycles per iteration on the
/// console: 30 cycles each.
///
/// [CBE-Handbook p:721 s:A.1.2] +17 (cr).
pub const PPU_FP_RECORD_EXTRA_CYCLES: u64 = 20;

/// The cycles from a move from the FPSCR to a dependent instruction.
///
/// Eight `mffs` to one register and their `bdnz` take 248.2 cycles an
/// iteration on the console.
///
/// [CBE-Handbook p:722 s:A.1.2] `mffs`: 11 to 28, stalled until older
/// vector-scalar operations complete.
pub const PPU_MFFS_LATENCY_CYCLES: u64 = 31;

/// The cycles from the cycle a vector-scalar op other than a load or
/// store, or a floating-point store's data, runs to the cycle it completes
/// for a younger `mffs`.
///
/// [CBE-Handbook p:722 s:A.1.2] `mffs` is stalled at VQ8 until older
/// vector-scalar operations complete.
///
/// In the `ppu_issue_mffs_gap` capture an `mffs`, 16 `li` and an `fadd`
/// take 44.00 cycles per iteration, and 16 `li`, an `fadd` and an `mffs`
/// take 42.00: the `mffs` waits past the `fadd` result. In the
/// `ppu_issue_mffs_stfd` and `ppu_issue_mffs_far` captures an `stfd` in
/// place of the `fadd` takes the same cycles per iteration.
pub const PPU_MFFS_VSU_COMPLETE_CYCLES: u64 = 28;

/// The cycles from the cycle an `mffs` runs to the earliest cycle a
/// younger vector-scalar op runs at, when a taken branch lands on that op
/// at an odd word.
///
/// The `ppu_issue_mffs_odd_target` capture times an `mffs`, one or eight
/// `li`, a `b` and an `fadd`, and also an `mffs`, a `b` and a `vaddubm`.
/// With the target at an odd word each loop takes 40.00 cycles an
/// iteration. With the target at an even word each takes 32.00 to 37.00.
/// The next `mffs` waits [`PPU_MFFS_VSU_COMPLETE_CYCLES`] past the op, so
/// the op runs 12 cycles after the `mffs` before it. An `mfvscr` in place
/// of the `mffs` takes 42.00 at either word.
pub const PPU_MFFS_ODD_TARGET_VSU_CYCLES: u64 = 12;

/// The cycles from the cycle an `mffs` runs to the earliest cycle any
/// younger vector-scalar op other than a load or store, or a younger
/// floating-point store's data, runs at.
///
/// The `ppu_issue_mffs_gap` and `ppu_issue_mffs_odd_target` captures time
/// an `mffs` and an `fadd` or a `vaddubm` two or three instructions after
/// it. Each loop takes 32.00 or 33.00 cycles per iteration. The op then
/// runs 4 or 5 cycles after the `mffs`, and the next `mffs` waits
/// [`PPU_MFFS_VSU_COMPLETE_CYCLES`] past it.
pub const PPU_MFFS_YOUNGER_VSU_CYCLES: u64 = 4;

/// The cycles a move from the CR takes and holds the branch unit.
///
/// The handbook gives about 34; eight `mfcr` to one register and their
/// `bdnz` take 212.6 cycles per iteration on the console.
///
/// [CBE-Handbook p:720 s:A.1.2] `mfcr`, `mfocrf`: about 34, one per 34
/// cycles.
pub const PPU_MFCR_CYCLES: u64 = 27;

/// The cycles a move from the XER takes and holds the fixed-point unit.
///
/// In the `ppu_issue_mfxer` capture, eight `mfxer` and their `bdnz` take
/// 219.44 cycles per iteration. An `mfxer` and eight `li` take 34.77
/// cycles: the `li` wait for the `mfxer`.
///
/// [CBE-Handbook p:720 s:A.1.2] `mfspr` of an SPR other than LR and CTR:
/// handled by the FXU and not pipelined; the pipeline stalls until
/// writeback.
pub const PPU_MFXER_CYCLES: u64 = 27;

/// The cycles from a move from the time base to a dependent instruction.
///
/// The handbook gives about 40; eight `mftb` to one register and their
/// `bdnz` take 365.6 cycles per iteration on the console.
///
/// [CBE-Handbook p:720 s:A.1.2] `mftb`: about 40.
pub const PPU_MFTB_LATENCY_CYCLES: u64 = 46;

/// The cycles a move from the time base holds the fixed-point unit: one
/// time-base tick.
///
/// On the console, eight back-to-back `mftb` to eight registers read
/// values at least one tick apart, most often one (`ppu_timebase_reads`).
/// One read a tick keeps every value distinct.
pub const PPU_MFTB_ISSUE_CYCLES: u64 = PPU_CYCLES_PER_TB_TICK;

/// The microwords of an `lha`.
///
/// The handbook gives 7. Four independent `lha` from one L1 line and
/// their `bdnz` take 86.6 cycles per iteration on the console: 21 cycles
/// each, the microcode ROM's 11 and 10 microwords.
///
/// [CBE-Handbook p:729 s:A.1.3.1] `lha`: 7 microwords.
pub const PPU_LHA_MICROWORDS: u8 = 10;

/// The microwords a store multiple or store string runs before it reads
/// its first source.
///
/// In the `ppu_issue_store_data_wait` capture neither `stmw r24` nor
/// `stswi r24` waits for a `lwz r24` just before it, and a `stw r24`
/// does.
pub const PPU_STORE_SOURCE_LEAD_MICROWORDS: u8 = 2;

/// The cycles a store multiple holds issue beyond its microwords.
///
/// [CBE-Handbook p:729 s:A.1.3.1] gives `stmw` 2 + 1 x words microwords.
/// In the `ppu_issue_stmw_words` capture, a loop of one `stmw` of 1, 2, 4
/// or 8 words takes 18.0, 19.1, 21.7 and 26.1 cycles per iteration. The
/// replay of each loop through the issue model lies within the console's
/// spread at this hold.
pub const PPU_STORE_MULTIPLE_EXTRA_CYCLES: u8 = 3;
