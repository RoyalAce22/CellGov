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
/// microcoded one opens a group of its own: the `ppu_issue_smt`
/// capture's loop of `lha` and `addi` pairs takes 107.66 cycles an
/// iteration beside a busy sibling and 90.26 alone. The 17.4 between
/// is near the nine holds, 18 cycles, that the model takes.
///
/// With this hold, the issue model times the three busy-sibling loops
/// of `ppu_issue_timing` at 19, 23 and 41 cycles per iteration against
/// the console's 19.24, 23.34 and 41.52: each inside the console's
/// spread.
///
/// [CBE-Handbook p:754 s:A.6.1] the threads take dispatch in turn, a
/// thread every other cycle.
pub const PPU_SMT_SIBLING_HOLD_CYCLES: u64 = 2;

/// The most cycles a sibling thread's stalls at the shared issue point
/// add to each of a thread's instructions, past the cycle the
/// instruction is ready: what a sibling of divides, square roots or long
/// operand waits adds. Microcode adds at most
/// [`PPU_SMT_MICROCODE_STALL_CYCLES`].
///
/// The `ppu_issue_shared` capture times five chains beside a sibling
/// running dependent `divd`, independent `divd`, `divw`, `fdiv`, `fsqrt`
/// or microcoded `lha`. Each instruction of the `add`, `addi`, `fadd` and
/// `ld` chains takes about its own latency and 13 cycles more, whichever
/// of the six the sibling runs and whichever unit the chain uses, though
/// the sibling's instructions take between 24 and 94 cycles each. The
/// `fadd` chain beside `lha` takes 7.7 more. A dependent `mulli` takes
/// about 16 to 25 more.
///
/// The `ppu_issue_loop_shape` capture, taken twice, puts the mean wait
/// beside a dependent `divd` sibling that holds its thread at 19 to 30
/// cycles, and within one loop's five runs it spreads from near zero to
/// about 36. A sibling loop in assembly puts it above a loop that returns
/// to C between rounds in five of six cells. A time-base read between
/// rounds puts it in no order. The 13 here is the level the other
/// captures hold.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at IS2 stalls both threads.
///
/// [CBE-Handbook p:753 s:A.5] a nonpipelined or microcoded instruction
/// issues alone.
pub const PPU_SMT_SHARED_STALL_CYCLES: u64 = 13;

/// The interval between two dispatch groups of a thread, as a share of a
/// sibling's divide period, while the sibling's divides stall the shared
/// issue point back to back.
///
/// The `ppu_issue_fdiv_window` capture times loops of K independent
/// `addi` and a `bdnz` beside a lower-priority sibling. The sibling runs
/// back-to-back dependent `fdiv` and never waits for a divide's result.
/// Most runs of each loop take one of these intervals per iteration for
/// each dispatch group. In divide periods, an iteration of most runs
/// takes:
///
/// - two groups: 2.69;
/// - three groups: 4.02;
/// - four groups: 5.36;
/// - five groups: 6.69;
/// - seven groups: 9.36;
/// - nine groups: 12.03.
///
/// A loop of one group takes 1.47. The `ppu_issue_fdiv_chain` capture
/// puts a dependent `add` chain on the same intervals, so each dispatch
/// group waits once. The `ppu_issue_divide_window_forms` capture gives
/// the same periods beside back-to-back `fsqrt`.
///
/// The console's interval is about 4/3 of its divide period of 78 cycles.
/// CellGov's divides run 74 cycles apart. At 5/4 of that, the model times
/// each loop of `ppu_issue_fdiv_window` and `ppu_issue_fdiv_chain` within
/// 11% of the console's median run.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at IS2 stalls both threads.
pub const PPU_SMT_DIVIDE_WINDOW_SHARE: (u64, u64) = (5, 4);

/// The most cycles a sibling's microcoded and other long non-divide
/// instructions add to each of a thread's instructions, past the cycle
/// the instruction is ready.
///
/// Beside a sibling of microcoded `lha` that holds its hardware thread,
/// each `add` of a dependent chain in the `ppu_issue_layout` capture
/// waits 9.3 to 10.2 cycles at seven line offsets of the chain when the
/// sibling's loop sits at +0x00, and 7.4 and 8.7 at the two held offsets
/// when it sits at +0x40. Each instruction of an FXU or load chain waits
/// 7.1 to 9.5 cycles in `ppu_issue_units` and 12.5 to 14.4 in
/// `ppu_issue_shared`. With ten, 6 of the 21 cells beside `lha` that the
/// three captures replay stay outside the replay tolerance: 2 in
/// `ppu_issue_layout`, 3 in `ppu_issue_units` and 1 in
/// `ppu_issue_shared`.
///
/// The `ppu_issue_lha_place` capture moves the sibling's loop through
/// every 16-byte offset of a line and puts its loads on the main
/// thread's line once. Each held cell waits 13.0 to 14.8 cycles, at
/// seven of the eight offsets and on either line; at +0x30 neither chain
/// held. The level moves with the probe and stays level across the
/// sibling's placements.
///
/// No capture times a sibling of `mfcr` or `mfocrf`, the other long
/// instructions this cap covers.
pub const PPU_SMT_MICROCODE_STALL_CYCLES: u64 = 10;

/// The cycles a sibling that spends all its cycles on `mtvscr` adds to
/// each of a thread's instructions, of any class but a store, past the
/// cycle the instruction is ready.
///
/// [CBE-Handbook p:742 s:A.3.2] an `mtvscr` stalls at issue until every
/// older instruction completes. [CBE-Handbook p:301 s:10.2.3.1] a stall
/// at the shared issue point stalls both threads.
///
/// Beside a sibling of back-to-back `mtvscr` a run's cycles move with how
/// the two threads line up, so the figures here are the mean of each
/// chain's five runs. Each instruction of a chain waits these cycles more
/// than beside a sibling of `addi`:
///
/// - independent `vaddubm` in the `ppu_issue_vscr_smt` capture: 22.5;
/// - independent `addi` in the same capture: 19.0;
/// - dependent `fadd` in the same capture: 24.9;
/// - `lwz` in the `ppu_issue_vscr_smt_lsu` capture: 20.3;
/// - `lvx` in the same capture: 23.2.
///
/// With 22, the model times the eight chains of the two captures beside
/// that sibling within 23% of the mean.
pub const PPU_SMT_MTVSCR_STALL_CYCLES: u64 = 22;

/// The share of [`PPU_SMT_MTVSCR_STALL_CYCLES`], as a fraction numerator
/// over denominator, that a sibling's `mtvscr` adds to each store.
///
/// In the `ppu_issue_vscr_smt_lsu` capture each `stw` of a chain beside a
/// sibling of back-to-back `mtvscr` waits 9.1 cycles more than beside a
/// sibling of `addi`. That figure, the mean of five runs, is about half
/// of a load's 20.3.
pub const PPU_SMT_MTVSCR_STORE_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of [`PPU_SMT_MTVSCR_STALL_CYCLES`], as a fraction numerator
/// over denominator, that a sibling's `mtvscr` adds for each of its recent
/// cycles in which it waits for its own held VSU work.
///
/// The `ppu_issue_vscr_smt` capture fixes the share: beside a sibling of an
/// `mtvscr` and seven `vaddubm`, 16 independent `addi` take 98.79 cycles
/// per iteration on the mean of five runs. With a quarter the model gives
/// 102, and with none 47.
///
/// A store waits all of this share. In the `ppu_issue_vscr_smt_drain`
/// capture, 8 `stw` beside that sibling take 47.8 cycles per iteration on
/// the mean of five runs. The model gives 52.8 with all of the share, and
/// 30.7 with [`PPU_SMT_MTVSCR_STORE_STALL_SHARE`] of it.
pub const PPU_SMT_MTVSCR_DRAIN_STALL_SHARE: (u64, u64) = (1, 4);

/// The share of a sibling's mean wait past its in-order floor, for its
/// operands or a busy unit, as a fraction numerator over denominator,
/// that it adds to each of a thread's instructions, up to
/// [`PPU_SMT_SHARED_STALL_CYCLES`].
///
/// A sibling of dependent `mulld`, whose instructions each wait about 13
/// cycles, adds about 6 to 7 cycles to each instruction of the `add` and
/// `addi` chains in the `ppu_issue_shared` capture, and 8 to 9 in
/// `ppu_issue_units`. Half the wait replays the `ppu_issue_shared`
/// capture's `add` chain within the replay tolerance. The `ppu_issue_units`
/// capture's `add` chain beside `mulld` waits more, and its replay keeps
/// that cell as a residual.
pub const PPU_SMT_DEPENDENT_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of a sibling's mean wait past its in-order floor, as a
/// fraction numerator over denominator, that it adds to each of a
/// thread's multiplies, up to [`PPU_SMT_SHARED_STALL_CYCLES`].
///
/// In the `ppu_issue_multiply` capture a sibling of dependent `mulld`,
/// whose instructions each wait about 13 cycles, adds 8.8 to 9.2 cycles
/// to each multiply in the slowest of five runs.
pub const PPU_SMT_MULTIPLY_DEPENDENT_STALL_SHARE: (u64, u64) = (2, 3);

/// The share, as a fraction numerator over denominator, of the stall a
/// sibling's microcode and operand waits add that an instruction issuing
/// to the VSU alone waits. A sibling's divides and square roots stall it
/// in full.
///
/// In the `ppu_issue_units` capture each instruction of an FP chain waits
/// 4 to 7 cycles beside a sibling of microcoded `lha` or dependent
/// `mulld`, and each instruction of an FXU or load chain 6 to 10. Beside
/// a sibling of `divd` or `fdiv` both wait 11 to 17, apart from the `ld`
/// chain beside `divd`, whose runs spread from 1 to 15. In
/// `ppu_issue_shared` a dependent `fadd` waits 7.7 beside `lha` and an
/// `add` 14.4.
///
/// [CBE-Handbook p:301 s:10.2.3.1] a stall at the VSU issue queue stalls
/// both threads only when it also stalls IS2, and the queue's 2-stage
/// buffer accepts up to four more instructions before it does.
pub const PPU_SMT_VSU_STALL_SHARE: (u64, u64) = (1, 2);

/// The share of an LV2 call's round trip a runnable sibling thread adds
/// when it makes no LV2 calls of its own.
///
/// In the `ppu_lv2_call_sibling` capture the cheapest call takes 952
/// cycles alone and 1120 beside a sibling of `addi`. A yield that does not
/// switch threads takes 1444 and 1811.
pub const PPU_SMT_SYSCALL_SIBLING_SHARE: (u64, u64) = (1, 5);

/// The share of an LV2 call's round trip a runnable sibling thread adds
/// when it spends all its recent cycles in LV2 calls of its own.
///
/// In the `ppu_lv2_call_sibling` capture the cheapest call takes 1670
/// cycles beside a sibling that makes the same call, and 1688 beside one
/// that yields. A yield that does not switch threads takes 2689 and 2535.
pub const PPU_SMT_SYSCALL_KERNEL_SIBLING_SHARE: (u64, u64) = (4, 5);
