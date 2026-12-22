# The PPE instruction pipeline

The facts behind the PPE issue model of CellGov: fetch, issue and
dispatch, the unit latencies, the two hardware threads, the VSU and the
FPU, and the cost of the system call path. The documented facts come
from the Cell Broadband Engine Programming Handbook. The measured facts
come from captures on the reference console (CECH-2001A, 4.93 CEX),
under `tests/micro/<subsystem>/<probe>/ps3/cech20-cex-493/`. A probe
times each loop with `mftb` five times, unless a row gives another
count. The `ppu_issue_fdiv_window`, `ppu_issue_fdiv_chain`,
`ppu_issue_divide_window_forms`, `ppu_issue_viq_depth` and
`ppu_issue_viq_spaced` probes time each loop fifteen times. The items of
`cellgov_ps3_abi::hw::ppu_issue` point here. Loads, stores and the caches
are on [ppu_storage.md](ppu_storage.md). [../README.md](../README.md)
gives the form of a page.

## The time base

| Fact | Citation |
| --- | --- |
| At `PPU_CYCLES_PER_TB_TICK`, the fastest run of the empty `bdnz` loop reads 8.015 cycles per iteration. | `ppu_issue_timing` |
| At `PPU_CYCLES_PER_TB_TICK`, the fastest run of eight independent `addi` reads 12.04 cycles per iteration, and of eight dependent L1 loads 40.04. | `ppu_issue_timing` |
| A ratio of 39 or 41 puts the empty `bdnz` loop at 7.8 or 8.2 cycles per iteration. | `ppu_issue_timing` |

## Fetch

| Fact | Citation |
| --- | --- |
| IB1 loads the instruction buffer and IB2 unloads it. | [CBE-Handbook p:754 s:A.6.1] |
| Decode takes ID1 to ID3, and issue takes IS1 to IS2. | [CBE-Handbook p:755 s:A.6.1] |
| Eight compares, each with a `bne` that falls through, and the loop's `bdnz` take 39.1 cycles per iteration. | `ppu_issue_timing` |
| Eight `cmpwi; beq` or `cmpw; beq` taken to the next instruction, and the loop's `bdnz`, take 38 to 52 cycles per iteration. | `ppu_issue_quickened_forms` |
| Eight `cmpwi; bne` that fall through, and the loop's `bdnz`, take 40 to 48 cycles per iteration. | `ppu_issue_quickened_forms` |
| With each such `beq` timed as a predicted-taken fetch, the issue model gives 72 cycles for that loop. | `ppu_issue_quickened_forms` |

## The fixed-point unit

| Fact | Citation |
| --- | --- |
| Eight dependent `mulli` and their `bdnz` take 65.8 cycles per iteration. | `ppu_issue_table` |
| Eight dependent `mullw` and their `bdnz` take 90.8 cycles per iteration. | `ppu_issue_table` |
| The probe's dependent `divd` of a 33-bit dividend by 1 takes 48 cycles. | `ppu_issue_timing` |
| For a `divd` of a 33-bit dividend by 1, the handbook's divide formula gives 38 cycles. | [CBE-Handbook p:718 s:A.1.2] |
| Eight `mfxer` and their `bdnz` take 219.44 cycles per iteration. | `ppu_issue_mfxer` |
| An `mfxer` and eight `li` take 34.77 cycles per iteration. | `ppu_issue_mfxer` |
| Eight `mftb` to one register and their `bdnz` take 365.6 cycles per iteration. | `ppu_issue_table` |
| Eight back-to-back `mftb` to eight registers read values at least one tick apart, most often one. | `ppu_timebase_reads` |
| 32 `li` to one register take 33 cycles per iteration, as 32 `li` to eight registers do. | `ppu_issue_mfvscr_younger` |

## The branch unit

| Fact | Citation |
| --- | --- |
| Eight `mfcr` to one register and their `bdnz` take 212.6 cycles per iteration. | `ppu_issue_table` |

## The floating-point unit

| Fact | Citation |
| --- | --- |
| Eight dependent `fadd.`, each of which writes CR1 again, and their `bdnz` take 238.9 cycles per iteration. | `ppu_issue_table` |
| Eight `mffs` to one register and their `bdnz` take 248.2 cycles per iteration. | `ppu_issue_table` |
| A loop of an `mtvscr` and an `stfd`, `stfs` or `stfiwx` takes 70.62 to 71.34 cycles per iteration. | `ppu_issue_vscr_mem` `ppu_issue_vscr_mem_forms` |
| A loop of an `mtvscr` and an `stvx` takes 59.55 cycles per iteration. | `ppu_issue_vscr_mem` |
| A `sync`, `lwsync`, `isync` or `sc` after an `stfd` takes 19 to 23 cycles per iteration more than after an `std`. | `ppu_issue_fp_store_drain` |
| An `mfvscr` after an `stfd` takes 13 cycles per iteration more than after an `std`. | `ppu_issue_fp_store_drain` |
| An `mffs`, 16 `li` and an `fadd` take 44.00 cycles per iteration. | `ppu_issue_mffs_gap` |
| 16 `li`, an `fadd` and an `mffs` take 42.00 cycles per iteration. | `ppu_issue_mffs_gap` |
| An `stfd` in place of the `fadd` takes the same cycles per iteration, at every distance from the `mffs` and at either word. | `ppu_issue_mffs_stfd` `ppu_issue_mffs_far` |
| A loop of an `mffs`, one or eight `li`, a `b` and an `fadd` takes 40.00 cycles per iteration when the branch target is at an odd word. | `ppu_issue_mffs_odd_target` |
| A loop of an `mffs`, a `b` and a `vaddubm` takes 40.00 cycles per iteration when the branch target is at an odd word. | `ppu_issue_mffs_odd_target` |
| With the branch target at an even word, each of those loops takes 32.00 to 37.00 cycles per iteration. | `ppu_issue_mffs_odd_target` |
| An `mfvscr` in place of the `mffs` takes 42.00 cycles per iteration at either word. | `ppu_issue_mffs_odd_target` |
| An `mffs` and an `fadd` or a `vaddubm` two or three instructions after it take 32.00 or 33.00 cycles per iteration. | `ppu_issue_mffs_gap` `ppu_issue_mffs_odd_target` |
| An `mffs` after 32 `li` takes 33.00 cycles per iteration, one cycle per instruction. | `ppu_issue_store_drain_distance` |
| An `mffs` and an `fadd` in one pair take 61.00 cycles per iteration. | `ppu_issue_mffs_gap` |
| The same two words across a pair boundary take 31.00 cycles per iteration. | `ppu_issue_mffs_align` |
| A loop of a floating-point store and an `mfvscr` takes 53.00 cycles per iteration. | `ppu_issue_fp_store_drain` `ppu_issue_fp_store_vscr` |

## The VSU issue queue

| Fact | Citation |
| --- | --- |
| A stall at the VSU issue queue stalls both threads only when it also stalls IS2. | [CBE-Handbook p:301 s:10.2.3.1] |
| The queue's 2-stage buffer takes up to four more instructions while VQ8 stalls. | [CBE-Handbook p:301 s:10.2.3.1] |
| An issue cycle with no VSU instruction sends a bubble down the queue, and the queue does not compress bubbles. | [CBE-Handbook p:757 s:A.6.2] |
| Beside a sibling that runs N dependent `fdiv` and then 256 independent `addi` each round, a loop of 16 independent `addi` takes 34.5 to 35.5 cycles per iteration for N from 1 to 7. | `ppu_issue_viq_depth` |
| The same loop takes 40.1 cycles per iteration for N = 8, 48.2 for N = 10 and 75.8 for N = 16. | `ppu_issue_viq_depth` |
| Past N = 7, each divide adds about one divide latency to the sibling's round. | `ppu_issue_viq_depth` |
| With an `addi` after each `fdiv`, the loop slows from N = 5, at 39.25 cycles per iteration, and by about 4.5 cycles for each divide more. | `ppu_issue_viq_spaced` |
| A sibling's round of divides and the work between them takes 300 to 1250 cycles. | `ppu_issue_viq_depth` |
| An `mtvscr` before an `lfd` or `lvx` in a pointer chase adds 55 to 58 cycles per iteration when each load misses the L2, and 59 to 60 when each load hits the L1. | `ppu_issue_vscr_miss` |

## The VSCR moves

| Fact | Citation |
| --- | --- |
| A loop of one `mfvscr` takes 40.25 cycles per iteration. | `ppu_issue_vscr` |
| An `mfvscr v1` and a dependent `vaddubm v2, v1, v1` take 44.31 cycles per iteration. | `ppu_issue_vscr` |
| An `mfvscr` and 32, 48 and 64 independent `li` take 53.00, 70.92 and 86.17 cycles per iteration. | `ppu_issue_mfvscr_younger` |
| An `mfvscr` alone takes 40.00 cycles per iteration. | `ppu_issue_mfvscr_gap` |
| An `mfvscr` with an independent `fadd` takes 41.00 cycles per iteration, and with an independent `vaddubm` 41.03. | `ppu_issue_mfvscr_gap` |
| An `mfvscr`, 16 `li` and an `std`, `stw` or `stb` take 48.00 cycles per iteration, 8 more than with no store. | `ppu_issue_store_drain_distance` |
| With 4 or 8 `li` after the `std`, the loop still takes 48.00 cycles per iteration. | `ppu_issue_store_drain_distance` |
| With 16 or 32 `li` after the `std`, the loop costs what the `li` cost. | `ppu_issue_store_drain_distance` |
| An `mfvscr`, 16 `li` and an `stvx` take 56.00 cycles per iteration. | `ppu_issue_store_drain_distance` |
| An `mfvscr`, 16 `li` and an `stfd`, `stfs` or `stfiwx` take 67.00 to 67.23 cycles per iteration. | `ppu_issue_store_drain_distance` |
| An `mfvscr`, 8, 16 or 32 `li` and an `stfd` take 59.05, 67.00 and 83.33 cycles per iteration. | `ppu_issue_fp_store_vscr` |
| An `mfvscr`, 16 `li` and 1, 2, 3, 4, 5, 6 or 8 `std` to other doublewords take 48.00, 52.00, 53.00, 54.26, 55.00, 56.00 and 58.00 cycles per iteration. | `ppu_issue_mfvscr_stores` |
| An `mfvscr`, 16 `li` and two `std` to one doubleword take 56.14 cycles per iteration. | `ppu_issue_mfvscr_stores` |
| An `mfvscr`, 16 `li` and two `stw` to one doubleword take 56.06 cycles per iteration. | `ppu_issue_mfvscr_stores` |
| An `mfvscr`, 16 `li` and two `std` to two doublewords take 52.00 cycles per iteration. | `ppu_issue_mfvscr_stores` |
| A loop of one `mtvscr` takes 42.54 cycles per iteration, and 42.23 with four `addi` after it. | `ppu_issue_vscr` |
| An `mtvscr` and four independent `vaddubm` take 63.40 cycles per iteration. | `ppu_issue_vscr` |
| A loop of `mtvscr; vaddubm` takes 58 cycles per iteration, alone or with up to 32 `addi` after it. | `ppu_issue_vscr_queue` |

## Microcode

| Fact | Citation |
| --- | --- |
| Four independent `lha` from one L1 line and their `bdnz` take 86.6 cycles per iteration. | `ppu_issue_table` |
| A loop of one `stmw` of 1, 2, 4 or 8 words takes 18.0, 19.1, 21.7 and 26.1 cycles per iteration. | `ppu_issue_stmw_words` |

## The two hardware threads

| Fact | Citation |
| --- | --- |
| A stall at IS2 stalls both threads. | [CBE-Handbook p:301 s:10.2.3.1] |
| A nonpipelined or microcoded instruction issues alone. | [CBE-Handbook p:753 s:A.5] |
| A loop of `lha` and `addi` pairs takes 107.66 cycles per iteration beside a busy sibling and 90.26 alone. | `ppu_issue_smt` |
| Beside a busy sibling, the loops of eight independent `addi`, eight dependent `add` and eight dependent L1 loads take 19.24, 23.34 and 41.52 cycles per iteration. | `ppu_issue_timing` |
| Beside a sibling of dependent `divd`, independent `divd`, `divw`, `fdiv`, `fsqrt` or microcoded `lha`, each instruction of the `add`, `addi`, `fadd` and `ld` chains takes about its own latency and 13 cycles more. | `ppu_issue_shared` |
| The sibling's instructions in those loops take between 24 and 94 cycles each. | `ppu_issue_shared` |
| Each instruction of the `fadd` chain beside `lha` takes 7.7 cycles more. | `ppu_issue_shared` |
| Each dependent `mulli` beside those siblings takes about 16 to 25 cycles more. | `ppu_issue_shared` |
| The mean wait beside a dependent `divd` sibling that holds its thread is 19 to 30 cycles, in each of two captures. | `ppu_issue_loop_shape` |
| Within one loop's five runs, that wait spreads from near zero to about 36 cycles. | `ppu_issue_loop_shape` |
| A sibling loop in assembly puts the wait above a loop that returns to C between rounds in five of six cells. | `ppu_issue_loop_shape` |
| A time-base read between rounds puts the wait in no order. | `ppu_issue_loop_shape` |
| Beside a lower-priority sibling of back-to-back dependent `fdiv`, most runs of a loop of K independent `addi` and a `bdnz` take one interval per iteration for each dispatch group. | `ppu_issue_fdiv_window` |
| In divide periods, an iteration of most runs takes 2.69 for two groups, 4.02 for three, 5.36 for four, 6.69 for five, 9.36 for seven and 12.03 for nine. | `ppu_issue_fdiv_window` |
| A loop of one dispatch group takes 1.47 divide periods per iteration. | `ppu_issue_fdiv_window` |
| The console's interval is about 4/3 of its divide period of 78 cycles. | `ppu_issue_fdiv_window` |
| A dependent `add` chain takes the same intervals, one wait for each dispatch group. | `ppu_issue_fdiv_chain` |
| Back-to-back `fsqrt` give the same periods as back-to-back `fdiv`. | `ppu_issue_divide_window_forms` |
| Beside a sibling of microcoded `lha` that holds its hardware thread, each `add` of a dependent chain waits 9.3 to 10.2 cycles at seven line offsets of the chain when the sibling's loop sits at +0x00. | `ppu_issue_layout` |
| Each `add` waits 7.4 and 8.7 cycles at the two held offsets when the sibling's loop sits at +0x40. | `ppu_issue_layout` |
| Beside a sibling of `lha`, each instruction of an FXU or load chain waits 7.1 to 9.5 cycles. | `ppu_issue_units` |
| Beside a sibling of `lha`, each instruction of an FXU or load chain waits 12.5 to 14.4 cycles. | `ppu_issue_shared` |
| With the sibling's loop at each 16-byte offset of a line, and its loads once on the main thread's line, each held cell waits 13.0 to 14.8 cycles, at seven of the eight offsets and on either line. | `ppu_issue_lha_place` |
| At +0x30, neither chain held. | `ppu_issue_lha_place` |
| The wait moves with the probe and stays level across the sibling's placements. | `ppu_issue_lha_place` |
| An `mtvscr` stalls at issue until every older instruction completes. | [CBE-Handbook p:742 s:A.3.2] |
| Beside a sibling of back-to-back `mtvscr`, a run's cycles move with how the two threads line up. | `ppu_issue_vscr_smt` |
| Beside that sibling, each independent `vaddubm` waits 22.5 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt` |
| Beside that sibling, each independent `addi` waits 19.0 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt` |
| Beside that sibling, each dependent `fadd` waits 24.9 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt` |
| Beside that sibling, each `lwz` waits 20.3 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt_lsu` |
| Beside that sibling, each `lvx` waits 23.2 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt_lsu` |
| Beside that sibling, each `stw` waits 9.1 cycles more than beside a sibling of `addi`, on the mean of five runs. | `ppu_issue_vscr_smt_lsu` |
| Beside a sibling of an `mtvscr` and seven `vaddubm`, 16 independent `addi` take 98.79 cycles per iteration on the mean of five runs. | `ppu_issue_vscr_smt` |
| Beside the same sibling, 8 `stw` take 47.8 cycles per iteration on the mean of five runs. | `ppu_issue_vscr_smt_drain` |
| A sibling of dependent `mulld`, whose instructions each wait about 13 cycles, adds about 6 to 7 cycles to each instruction of the `add` and `addi` chains. | `ppu_issue_shared` |
| A sibling of dependent `mulld` adds 8 to 9 cycles to each instruction of the `add` and `addi` chains. | `ppu_issue_units` |
| A sibling of dependent `mulld` adds 8.8 to 9.2 cycles to each multiply in the slowest of five runs. | `ppu_issue_multiply` |
| Each instruction of an FP chain waits 4 to 7 cycles beside a sibling of microcoded `lha` or dependent `mulld`, and each instruction of an FXU or load chain 6 to 10. | `ppu_issue_units` |
| Beside a sibling of `divd` or `fdiv`, each instruction of an FP chain or of an FXU or load chain waits 11 to 17 cycles, apart from the `ld` chain beside `divd`. | `ppu_issue_units` |
| The runs of the `ld` chain beside `divd` spread from 1 to 15 cycles of wait. | `ppu_issue_units` |
| A dependent `fadd` waits 7.7 cycles beside `lha`, and an `add` 14.4. | `ppu_issue_shared` |
| The cheapest LV2 call takes 952 cycles alone and 1120 beside a sibling of `addi`. | `ppu_lv2_call_sibling` |
| A yield that does not switch threads takes 1444 cycles alone and 1811 beside a sibling of `addi`. | `ppu_lv2_call_sibling` |
| The cheapest LV2 call takes 1670 cycles beside a sibling that makes the same call, and 1688 beside one that yields. | `ppu_lv2_call_sibling` |
| A yield that does not switch threads takes 2689 cycles beside a sibling that makes the cheapest call, and 2535 beside one that yields. | `ppu_lv2_call_sibling` |
| Each `mulli` beside a sibling of `lha` waits 14.8 to 16.2 cycles, more than any other chain beside that sibling. | `ppu_issue_shared` |
| A lower-priority thread beside a dependent chain issues about once for each of the chain's instructions, though the chain cannot use the slots between them. | `ppu_issue_sibling` |
| A sibling of an `mtvscr` and seven `vaddubm` keeps 0.33 of its rate beside a chain of an `mtvscr` and four `vaddubm`, and 0.40 beside eight dependent `fadd`. | `ppu_issue_vscr_smt` |
| Without the wait behind the sibling's VSU work, the issue model gives 0.45 and 0.66 for those two rates, and with it 0.37 and 0.37. | `ppu_issue_vscr_smt` |
| With `PPU_SMT_MTVSCR_STALL_CYCLES`, the issue model times the eight chains of the two captures beside a sibling of back-to-back `mtvscr` within 23% of their mean. | `ppu_issue_vscr_smt` `ppu_issue_vscr_smt_lsu` |
| With `PPU_SMT_MTVSCR_DRAIN_STALL_SHARE`, the issue model gives 102 cycles per iteration for the 16 `addi` beside a sibling of an `mtvscr` and seven `vaddubm`, and with no drain share 47. | `ppu_issue_vscr_smt` |
| With all of `PPU_SMT_MTVSCR_DRAIN_STALL_SHARE` on each store, the issue model gives 52.8 cycles per iteration for the 8 `stw` beside that sibling, and with `PPU_SMT_MTVSCR_STORE_STALL_SHARE` of it 30.7. | `ppu_issue_vscr_smt_drain` |
| Beside a sibling that runs one `divd` to each `bdnz`, each of a thread's instructions still waits 13 cycles or more. | `ppu_issue_chain` |
| Beside a sibling of dependent `divd` or `fdiv`, the slowest run of each multiply chain waits 23 to 33 cycles per instruction past the chain alone. | `ppu_issue_multiply` |
| Beside an `fdiv` sibling, the mean wait is 22 cycles per instruction for `mulli`, and 25 to 27 for `mullw`, `mulhw` and `mulld`. | `ppu_issue_multiply` |
| Beside a `divd` sibling, the mean wait is 24 to 26 cycles per instruction for `mullw`, `mulhw` and `mulld`, and 10 for `mulli`. | `ppu_issue_multiply` |
| The runs of the `mulli` chain beside `divd` spread from 1 to 27 cycles of wait. | `ppu_issue_multiply` |
| Beside a busy sibling, the younger instruction of a pair also waits the sibling's stall. | `ppu_issue_units` |
| Beside a busy sibling, a dependent `fadd` with an independent `addi` after each waits its latency and both stalls. | `ppu_issue_units` |
| When a sibling's `mtvscr` stall overlaps the thread's own `mtvscr`, the issue model gives a loop of an `mtvscr` and four `vaddubm` beside a sibling of `mtvscr` 22% over the console, on the mean of five runs. | `ppu_issue_vscr_smt` |
| With no such overlap, the issue model gives that loop 37% over the console. | `ppu_issue_vscr_smt` |
| Beside a sibling of an `mtvscr` and seven `vaddubm`, 8 independent `vaddubm` take 63.54 cycles per iteration on the median shared run, and 8 `li` take 57.84. | `ppu_issue_vscr_smt_runs` |
| Beside a sibling of an `mtvscr` and seven `vaddubm`, 8 dependent `fadd` take 117.40 cycles per iteration. | `ppu_issue_vscr_smt` |
| Beside a sibling of an `mtvscr` and seven `vaddubm`, a `vaddubm` chain slows from 17.9 to 61.4 cycles, and beside a sibling of back-to-back `mtvscr` to 220. | `ppu_issue_vscr_smt` |
| Beside an `fdiv` sibling, an L2 miss waits out the stall of every instruction after it, about 40 cycles each, past the issue model's own stall. | `ppu_issue_miss` |
| Beside an `fdiv` sibling, a load of bytes that a store just queued costs more over a load of another line than it does alone, also with four `addi` between the store and the load. | `ppu_issue_stall_release` |
| Beside an `fdiv` sibling, a `divd` with four independent loads after it costs most of what it costs alone, over an `addi` with the same loads. | `ppu_issue_stall_release` |
| Beside an `fdiv` sibling, in the fastest runs, a touch, 8 `addi` and a load of the touched line take 172 cycles per iteration more than alone. | `ppu_issue_stall_pending` |
| Beside an `fdiv` sibling, in the fastest runs, an `mtvscr`, 8 `addi` and a `vaddubm` take 88.69 cycles per iteration more than the same loop with no `addi`. | `ppu_issue_stall_pending` |
| Beside back-to-back `fdivs` or `fsqrts`, the loops keep no divide window. | `ppu_issue_divide_window_forms` |
| Beside back-to-back `divd`, the runs of `ppu_issue_divide_window_forms` keep the divide window. | `ppu_issue_divide_window_forms` |
| The longer runs of `ppu_issue_loop_shape` keep less of the window beside back-to-back `divd`. | `ppu_issue_loop_shape` |

## The system call path

| Fact | Citation |
| --- | --- |
| A loop of `sys_time_get_timebase_frequency` calls takes 949 cycles per iteration. | `ppu_issue_timing` |
| The probe makes 4096 uncontended calls a loop, five runs each. | `ppu_lv2_call_cost` |
| The rest of the probe's loop takes 13 cycles beside the cheapest call's round trip. | `ppu_lv2_call_cost` |
| A call that writes a result to guest memory takes 5889 to 8956 cycles. | `ppu_lv2_call_cost` |
| A call on a semaphore, event flag or mutex that writes no result takes 2161 to 2587 cycles. | `ppu_lv2_call_cost` |
| `sys_ppu_thread_yield` with no other thread runnable takes 1451 cycles. | `ppu_lv2_call_cost` |
| The probe times `sys_process_getpid` and `sys_memory_get_page_attribute`, and the rest of its loop takes 15 cycles beside the cheapest call's round trip. | `ppu_lv2_call_paths` |
| The probe times eight more calls on their success path, and the rest of its loop takes 41 cycles beside the cheapest call's round trip. | `ppu_lv2_call_untimed` |
| A semaphore wait that does not block, a condition signal with no waiter and `sys_process_getppid` take 2437 to 2781 cycles. | `ppu_lv2_call_untimed` |
| The calls of that probe that write a result take 5362 to 9301 cycles. | `ppu_lv2_call_untimed` |
| The probe creates and destroys 128 objects of each synchronization class a run. | `ppu_lv2_call_lifecycle` |
| The rest of a create loop takes 18 cycles, and the rest of a destroy loop 15, beside the cheapest call's round trip. | `ppu_lv2_call_lifecycle` |
| A create takes 9833 to 14097 cycles, and a destroy 4736 to 5480. | `ppu_lv2_call_lifecycle` |
| The probe times each PRX module, thread and memory call alone, 32 times, between other kernel work. | `ppu_lv2_call_heavy` |
| The cheapest call's median sample takes 2511 cycles over its round trip. | `ppu_lv2_call_heavy` |
| A module start and a module stop each make one call of the first phase and one of the second. | `ppu_lv2_call_heavy` |
| The module is libadec.sprx, and the allocation is 1 MiB. | `ppu_lv2_call_heavy` |
| `_sys_prx_start_module` takes 1741649 cycles in its first phase and 31929 in its second. | `ppu_lv2_call_heavy` |
| `_sys_prx_stop_module` takes 31209 cycles in its first phase and 1155449 in its second. | `ppu_lv2_call_heavy` |
| The probe times the module calls on five modules of 16526 to 973170 bytes, as `ppu_lv2_call_heavy` times a call. | `ppu_lv2_call_sizes` |
| The module calls do not follow the module's size. | `ppu_lv2_call_sizes` |
| A module load takes 67172649 to 248357809 cycles. | `ppu_lv2_call_sizes` |
| The smallest module, libfiber.sprx, takes 116098049 cycles to load. | `ppu_lv2_call_sizes` |
| libadec.sprx takes 2.5 times its `ppu_lv2_call_heavy` load, and that capture loads no other module between its loads. | `ppu_lv2_call_sizes` |
| A first start phase takes 284209 to 1749529 cycles, and a second stop phase 189049 to 1238849. | `ppu_lv2_call_sizes` |
| libadec.sprx is the slowest module in both of those phases. | `ppu_lv2_call_sizes` |
| `sys_memory_free` on blocks of 64 KiB to 16 MiB takes 41129 to 601929 cycles, more as the block has more pages. | `ppu_lv2_call_sizes` |
| With 1 MiB pages, allocations of 1, 4 and 16 MiB, 16 rounds each, take 1493689, 6036369 and 23168529 cycles: the lower median sample, less the 2431 cycles that the cheapest call's median sample takes over its round trip. | `ppu_lv2_call_sizes` |
| The line of `PPU_MEMORY_ALLOCATE_1M_PAGE_CYCLES` runs through the 1 MiB and 16 MiB samples and gives the 4 MiB sample 3.4% short. | `ppu_lv2_call_sizes` |
| With 64 KiB pages, allocations of 64 KiB, 1 MiB and 4 MiB take 196409, 1966809 and 7349929 cycles, measured the same way. | `ppu_lv2_call_sizes` |
| The line of `PPU_MEMORY_ALLOCATE_64K_PAGE_CYCLES` runs through the 64 KiB and 4 MiB samples and gives the 1 MiB sample 3.4% short. | `ppu_lv2_call_sizes` |

## Blocked and resumed system calls

| Fact | Citation |
| --- | --- |
| Each probe times a handoff between two threads: the main thread wakes a helper and then waits, and the helper wakes the main thread and then waits for the next round. | `ppu_lv2_call_contended` `ppu_lv2_call_woken_forms` |
| A round of `sys_semaphore_wait` woken by `sys_semaphore_post` takes 49624 cycles, less the probe's own loop. | `ppu_lv2_call_contended` |
| A round of `sys_event_flag_wait` woken by `sys_event_flag_set` takes 61096 cycles, less the probe's own loop. | `ppu_lv2_call_woken_forms` |
| A round of `sys_event_queue_receive` woken by `sys_event_port_send` takes 58725 cycles, less the probe's own loop. | `ppu_lv2_call_woken_forms` |
| A round of `sys_cond_wait` woken by `sys_cond_signal` takes 26076 cycles, less the probe's own loop. | `ppu_lv2_call_woken_forms` |
| The semaphore handoff of this capture takes 51680 cycles a round, and its five runs spread over 8619 cycles. | `ppu_lv2_call_woken_forms` |
| A yield among three threads of one priority on the two hardware threads takes 8887 cycles, less the probe's own loop. | `ppu_lv2_call_contended` |
| A priority-500 thread that a spinner wakes every 2000 time-base ticks takes the hardware thread of a loop of the cheapest call at each wake, and costs the loop 21321 to 24514 cycles. | `ppu_lv2_call_preempted_forms` |
| An event flag handoff that `sys_event_flag_cancel` answers takes 65854 cycles a round, 4725 over the same handoff that a set answers. | `ppu_lv2_call_preempted_forms` |
| For an event queue receive that `sys_event_queue_destroy` with the force flag ends, the helper's `mftb` before the destroy and the receiver's `mftb` after its return are 29199 cycles apart on average. | `ppu_lv2_call_wait_ends` |
| The probe times each wait alone with timeouts of 1 to 1000 us, between two `mftb` reads. | `ppu_lv2_call_wait_ends` |
| Each entry of `PPU_SYSCALL_TIMED_OUT_ROUND_TRIPS` is the middle of three values, at the 6, 10 and 100 us timeouts: the wait's lower median sample, less its timeout and less the cycles that the two reads add beside the cheapest call's round trip. | `ppu_lv2_call_wait_ends` |
| A 1 us semaphore wait takes 14240 cycles in all. | `ppu_lv2_call_wait_ends` |
| At a 4 us timeout, each wait takes under 5 percent more than its timeout, its timed-out round trip and the two reads. | `ppu_lv2_call_wait_ends` |

## Refused system calls

| Fact | Citation |
| --- | --- |
| The rest of the probe's loop takes 13 cycles beside the cheapest call's round trip. | `ppu_lv2_call_refusals` |
| A call that takes no result pointer refuses an object ID that the kernel never issued in 1263 to 1473 cycles, about half its success path. | `ppu_lv2_call_paths` `ppu_lv2_call_refusals` |
| `sys_event_flag_get` and `sys_event_flag_trywait` refuse such an ID in 5775 and 5269 cycles. | `ppu_lv2_call_paths` |
| The `sys_semaphore_post` loop of `ppu_lv2_call_paths` takes 114 cycles more in `ppu_lv2_call_refusals`. | `ppu_lv2_call_paths` `ppu_lv2_call_refusals` |
| The rest of the probe's loop takes 20 cycles beside the cheapest call's round trip. | `ppu_lv2_call_live_errors` |
| A semaphore or mutex call refused after the lookup takes 2150 to 2475 cycles, 4 to 112 fewer than its success path. | `ppu_lv2_call_live_errors` |
| A post of a negative count takes 2051 cycles, 422 fewer than a post that succeeds. | `ppu_lv2_call_live_errors` |
| `sys_event_flag_trywait` whose bits do not match takes 6471 cycles. | `ppu_lv2_call_live_errors` |
| The rest of the probe's loop takes 17 cycles beside the cheapest call's round trip. | `ppu_lv2_call_arg_refusals` |
| A call refused for a null result pointer takes 955 to 5425 cycles fewer than its success path. | `ppu_lv2_call_arg_refusals` |
| A mutex trylock refused because another thread holds the mutex takes 157 cycles more than a trylock that succeeds, and 218 more than one refused because the caller holds the mutex. | `ppu_lv2_call_arg_refusals` |
