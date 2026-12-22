//! The costs that one hardware thread of the PPE puts on the other.

/// Eight independent `addi` and their `bdnz`, in cycles per iteration, with
/// the other hardware thread idle and then busy on independent `addi`.
pub const PPU_SMT_INDEPENDENT_ADDI_CYCLES: (u64, u64) = (12, 19);

/// Eight dependent `add` and their `bdnz`, in cycles per iteration, with
/// the other hardware thread idle and then busy.
pub const PPU_SMT_DEPENDENT_ADD_CYCLES: (u64, u64) = (16, 23);

/// Eight dependent L1 loads and their `bdnz`, in cycles per iteration,
/// with the other hardware thread idle and then busy.
pub const PPU_SMT_L1_CHASE_CYCLES: (u64, u64) = (40, 42);

/// The cycles a runnable sibling thread holds issue after each of a
/// thread's dispatch groups.
///
/// A group is the pair of instructions at one 8-byte-aligned address,
/// whether or not the two issue together. An instruction after a
/// microcoded one opens a group of its own. The `ppu_issue_smt` and
/// `ppu_issue_timing` captures check the value.
///
/// [CBE-Handbook p:754 s:A.6.1] the threads take dispatch in turn, a
/// thread every other cycle.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_SIBLING_HOLD_CYCLES: u64 = 2;

/// The most cycles a sibling thread's stalls at the shared issue point
/// add to each of a thread's instructions, past the cycle the
/// instruction is ready: what a sibling of divides, square roots or long
/// operand waits adds. Microcode adds at most
/// [`PPU_SMT_MICROCODE_STALL_CYCLES`].
///
/// The value is the level that the `ppu_issue_shared` capture holds. The
/// `ppu_issue_loop_shape` capture spreads the wait more widely.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at IS2 stalls both threads.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_SHARED_STALL_CYCLES: u64 = 13;

/// The interval between two dispatch groups of a thread, as a share of a
/// sibling's divide period, while the sibling's divides stall the shared
/// issue point back to back.
///
/// The share is of the model's divide period: its back-to-back `fdiv` run
/// [`PPU_FDIV_CYCLES`](super::PPU_FDIV_CYCLES) apart. The console's
/// interval is a larger share of its own, longer period. The value comes
/// from the `ppu_issue_fdiv_window` and `ppu_issue_fdiv_chain` captures.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at IS2 stalls both threads.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_DIVIDE_WINDOW_SHARE: (u64, u64) = (5, 4);

/// The most cycles a sibling's microcoded and other long non-divide
/// instructions add to each of a thread's instructions, past the cycle
/// the instruction is ready.
///
/// The value comes from the `ppu_issue_layout`, `ppu_issue_units`,
/// `ppu_issue_shared` and `ppu_issue_lha_place` captures. Six of the 21
/// cells beside `lha` that the first three captures replay stay outside
/// the replay tolerance.
///
/// No capture times a sibling of `mfcr` or `mfocrf`, the other long
/// instructions this cap covers.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_MICROCODE_STALL_CYCLES: u64 = 10;

/// The cycles a sibling that spends all its cycles on `mtvscr` adds to
/// each of a thread's instructions, of any class but a store, past the
/// cycle the instruction is ready.
///
/// [CBE-Handbook p:742 s:A.3.2] an `mtvscr` stalls at issue until every
/// older instruction completes. [CBE-Handbook p:301 s:10.2.3.1] a stall
/// at the shared issue point stalls both threads.
///
/// The value comes from the mean of five runs of each chain in the
/// `ppu_issue_vscr_smt` and `ppu_issue_vscr_smt_lsu` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_MTVSCR_STALL_CYCLES: u64 = 22;

/// The share of [`PPU_SMT_MTVSCR_STALL_CYCLES`], as a fraction numerator
/// over denominator, that a sibling's `mtvscr` adds to each store.
///
/// The value comes from the `ppu_issue_vscr_smt_lsu` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_MTVSCR_STORE_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of [`PPU_SMT_MTVSCR_STALL_CYCLES`], as a fraction numerator
/// over denominator, that a sibling's `mtvscr` adds for each of its recent
/// cycles in which it waits for its own held VSU work.
///
/// A store waits all of this share. The value comes from the
/// `ppu_issue_vscr_smt` and `ppu_issue_vscr_smt_drain` captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_MTVSCR_DRAIN_STALL_SHARE: (u64, u64) = (1, 4);

/// The share of a sibling's mean wait past its in-order floor, for its
/// operands or a busy unit, as a fraction numerator over denominator,
/// that it adds to each of a thread's instructions, up to
/// [`PPU_SMT_SHARED_STALL_CYCLES`].
///
/// The value comes from the `ppu_issue_shared` capture. The replay of the
/// `ppu_issue_units` capture keeps its `add` chain beside `mulld` as a
/// residual.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_DEPENDENT_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of a sibling's mean wait past its in-order floor, as a
/// fraction numerator over denominator, that it adds to each of a
/// thread's multiplies, up to [`PPU_SMT_SHARED_STALL_CYCLES`].
///
/// The value comes from the `ppu_issue_multiply` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_MULTIPLY_DEPENDENT_STALL_SHARE: (u64, u64) = (2, 3);

/// The share, as a fraction numerator over denominator, of the stall a
/// sibling's microcode and operand waits add that an instruction issuing
/// to the VSU alone waits. A sibling's divides and square roots stall it
/// in full.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at the VSU issue queue stalls
/// both threads only when it also stalls IS2, and the queue's 2-stage
/// buffer accepts up to four more instructions before it does.
///
/// The value comes from the `ppu_issue_units` and `ppu_issue_shared`
/// captures.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_VSU_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of an LV2 call's round trip a runnable sibling thread adds
/// when it makes no LV2 calls of its own.
///
/// The value comes from the `ppu_lv2_call_sibling` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_SYSCALL_SIBLING_SHARE: (u64, u64) = (1, 5);

/// The share of an LV2 call's round trip a runnable sibling thread adds
/// when it spends all its recent cycles in LV2 calls of its own.
///
/// The value comes from the `ppu_lv2_call_sibling` capture.
///
/// Facts: `docs/reference/facts/hw/ppu_timing.md`, section `The two hardware threads`.
pub const PPU_SMT_SYSCALL_KERNEL_SIBLING_SHARE: (u64, u64) = (4, 5);
