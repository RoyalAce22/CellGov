# The SPU core

The facts of the SPU core: its channels, its mailboxes, its
instruction set, its issue timing and its FPSCR. The facts come from
captures of the reference console, a CECH-2001A at 4.93 CEX, committed
under `tests/micro/spu/<capture>/ps3/cech20-cex-493/`, and from the CBE
documents. The items that point here are in
`cellgov_ps3_abi::hw::spu`, `cellgov_ps3_abi::hw::spu_isa`,
`cellgov_ps3_abi::hw::spu_issue` and `cellgov_ps3_abi::hw::spu_fpscr`.
[../README.md](../README.md) gives the form of a page.

## The channels

| Fact | Citation |
| --- | --- |
| A read of each write channel returns 0 and does not stop the SPU. | `spu_channel_direction_sweep` |
| A write to each read channel changes nothing and does not stop the SPU. | `spu_channel_direction_sweep` |
| The idle `rchcnt` of each channel 0 to 30 is the count that its access type gives. | `spu_tables` |
| An `rdch` of channels 5, 6, 10, 31, 69, 70, 71 and 127 reads 0. | `spu_reserved_access` |
| A `wrch` to channels 5, 6, 10, 31, 69, 70, 71 and 127 has no effect. | `spu_reserved_access` |
| An access to a reserved channel does not stop the SPU and latches no class 0 status. | `spu_reserved_access` |
| The `rchcnt` of each reserved channel is 0, except for the channels in `SPU_RESERVED_CHANNELS_COUNTING_ONE`. | `spu_tables` |

## The mailboxes

| Fact | Citation |
| --- | --- |
| The PPU stores five words in the inbound mailbox. After each store, `SPU_Mbox_Stat` shows 3, 2, 1, 0 and 0 free entries. | `spu_tables` |
| After the five stores, the SPU counts 4 entries and reads the first, second, third and fifth words. | `spu_tables` |
| The fifth store replaces the fourth word. | `spu_tables` |
| The `rchcnt` of `SPU_WrOutMbox` reads 1 while the mailbox is empty and 0 after one write. | `spu_tables` |

## The problem-state registers

| Fact | Citation |
| --- | --- |
| A raw SPU reads the words stored at `SPU_IN_MBOX_OFFSET` from `SPU_RdInMbox`. | `spu_tables` |
| A raw SPU reads the words stored at `SPU_SIG_NOTIFY_1_OFFSET` from `SPU_RdSigNotify1`. | `spu_raw_window_modes` |
| A raw SPU reads the words stored at `SPU_SIG_NOTIFY_2_OFFSET` from `SPU_RdSigNotify2`. | `spu_raw_window_modes` |

## `SPU_OPCODE_MAP`

| Fact | Citation |
| --- | --- |
| Each of dfceq, dfcmeq, dfcgt, dfcmgt and dftsv stops a raw SPU as an invalid instruction. | `spu_double_compares` |
| Each 11-bit prefix of a row whose `on_cbe` is true, with every other field zero, runs without the invalid-instruction stop. | `spu_opcode_sweep` |
| Each 11-bit prefix of the five optional compares stops with the invalid-instruction stop. | `spu_opcode_sweep` |
| Most 11-bit prefixes that match no row stop with the invalid-instruction stop. 65 of them do not, and the `console_opcode_sweep` test of `cellgov_spu` names them. | `spu_opcode_sweep` |

## The conversion scales

| Fact | Citation |
| --- | --- |
| csflt and cuflt follow the scale `TO_FLOAT_SCALE_BIAS` minus I8 at every I8. | `spu_convert_scales` |
| cflts and cfltu follow the scale `TO_INTEGER_SCALE_BIAS` minus I8 at every I8, apart from the exponent edges far past saturation. | `spu_convert_scales` |

## The SPU clock

| Fact | Citation |
| --- | --- |
| The `spu_issue_timing` capture times loops of 65536 iterations with the SPU decrementer. | `spu_issue_timing` |
| At `SPU_CYCLES_PER_TB_TICK`, every loop of the capture reads a whole number of cycles per iteration, to one part in a thousand. | `spu_issue_timing` |
| Loops of the capture read 4, 21, 28 and 41 cycles per iteration. | `spu_issue_timing` |

## The branch costs

| Fact | Citation |
| --- | --- |
| The capture places a loop of nop, ai and an unhinted brnz at fourteen target addresses. | `spu_issue_timing` |
| The loop runs 21 cycles per iteration when it lies in the first 64 bytes of a 128-byte line. | `spu_issue_timing` |
| The loop runs 22 cycles per iteration when it lies in the last 64 bytes of a 128-byte line. | `spu_issue_timing` |
| A hinted branch that is not taken, and that the hint stall holds, costs 16 cycles to the issue of the next instruction. | `spu_issue_timing` |
| A loop that issues its own hint twelve instructions before its branch runs 19 cycles per iteration. | `spu_issue_timing` |
| In that loop, the hint stall holds the branch until 18 cycles after the hint. | `spu_issue_timing` |
| A loop of sync, ai and a hinted brnz runs 38 cycles per iteration. | `spu_issue_timing` |
| The same loop with syncc runs 38 cycles per iteration. | `spu_issue_timing` |
| Each iteration of the sync loop pays two refetches: one after the sync, and one after the loop branch. | `spu_issue_timing` |
| The loop branch after a sync mispredicts, because the sync drops its hint. | `spu_issue_timing` |
| dsync takes the 4 cycles of a nop. | `spu_issue_timing` |

## The channel retry

| Fact | Citation |
| --- | --- |
| Two rchcnt in a row run 41 cycles per iteration. | `spu_issue_timing` |
| Two rchcnt six cycles apart run 16 cycles per iteration. | `spu_issue_timing` |

## The instruction fetch

| Fact | Citation |
| --- | --- |
| The `spu_issue_fetch` capture times loops of 64 to 224 lqa from a 128-byte-aligned target. | `spu_issue_fetch` |
| A loop of 88 lqa with its ai and brnz fills three lines and runs without a runout. | `spu_issue_fetch` |
| A loop of 96 lqa runs out once, in its fourth line. | `spu_issue_fetch` |
| The loop of 64 lqa, lnop and 64 lqa runs out once, though the lnop frees a slot 32 cycles into the window. | `spu_issue_fetch` |
| The loop of four times 32 lqa and lnop does not run out, and one of its lnop frees a slot 1 cycle into its window. | `spu_issue_fetch` |
| The capture bounds the prefetch window between 1 and 31 cycles. | `spu_issue_fetch` |
| Each loop of 96 to 128 lqa runs 17 cycles per iteration past its instruction count. | `spu_issue_fetch` |
| Each loop of 64 to 88 lqa runs 3 cycles per iteration past its instruction count. | `spu_issue_fetch` |
| The loops of 160 and 192 lqa run 31 cycles per iteration past their instruction count. | `spu_issue_fetch` |
| The loop of 224 lqa runs 45 cycles per iteration past its instruction count. | `spu_issue_fetch` |

## `FPSCR_DEFINED`

| Fact | Citation |
| --- | --- |
| After `fscrwr` of all ones, `fscrrd` reads back `FPSCR_DEFINED`. | `spu_float_truncation` |
| An overflow sets the flags of each single-precision slice. | `spu_float_truncation` |
| The double-precision flags and rounding fields follow each double operation. | `spu_double_policy` |
| The estimates set the divide-by-zero flags. | `spu_estimate_readout` |
