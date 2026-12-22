# The PPE storage subsystem

The facts behind the costs that CellGov's PPU issue model gives the
PPE's loads, stores, touches, cache operations and storage barriers:
the L1 and L2 data caches, the L1 sectors, memory, the data ERAT, the
data prefetch engine, the store queues, caching-inhibited accesses and
the barriers. They come from the Cell Broadband Engine Programming
Handbook and from the `ppu_issue_*` captures on the reference console
(CECH-2001A, 4.93 CEX), under
`tests/micro/<subsystem>/<probe>/ps3/cech20-cex-493/`. The constants of
`cellgov_ps3_abi::hw::ppu_issue::storage` and
`cellgov_ps3_abi::hw::ppu_issue::sector_cross` point here. A cycle
count from a capture is the fastest run of a loop or a pass, unless a
row says otherwise. [../README.md](../README.md) gives the form of a
page.

## The L1 data cache

| Fact | Citation |
| --- | --- |
| The L1 data cache is 32 KB. | [CBE-Handbook p:135 s:6.1] |
| A load takes 5 cycles to a dependent load and 2 cycles to a dependent FXU operation. | [CBE-Handbook p:716 s:A.1.2] |
| In a chain of L1 hits, a link of `ld; add` takes 7 cycles, `ld; add; add` 9, and `ld; mulld; add` 21. | `ppu_issue_victim_hit` |
| An `addi` takes 3 cycles more to the address of an `ld` or an `std` than to a dependent `addi`. | `ppu_issue_miss_chain` |
| A chain of `ldu` or of `stdu` takes 5 cycles per link. | `ppu_issue_miss_chain` |
| An `addi` takes 3 cycles more to the address of a `dcbt`, `dcbtst`, `dcbf`, `dcbst`, `dcbz`, `lwz`, `stfd`, `lvx` or `stvx` than to a dependent `addi`. | `ppu_issue_address_forms` `ppu_issue_address_flush` |
| A chain of `ld 12,8(12)` over L1 sets takes 40 cycles per link, and with an `add` between the loads 46. | `ppu_issue_miss_chain` |
| A load-miss queue entry takes a new request 7 cycles after the final data beat of its reload comes back from the L2. | [CBE-Handbook p:137 s:6.1.3.7] |
| The data prefetch engine holds 8 `dcbt` instructions. | [CBE-Handbook p:134 s:6.1.2.2] |
| A load after a touch of its line and N touches of other lines in its set costs, with N from 1 to 6, about what the N touches cost it with no touch of its line. | `ppu_issue_touch_queue` |
| With N of 7 or 8, or N of 6 and a second touch of the load's line, the load waits for its line's touch alone. | `ppu_issue_touch_queue` |
| Touches in other sets do not count toward N, and the spacing of the touches does not change the count. | `ppu_issue_touch_queue` |
| A touch that finds its line in the L1 set does not count toward N. | `ppu_issue_touch_hit_count` |
| A load after a touch reload returns misses only the line that the touch chose, with or without a hit on a line of the set before the return. | `ppu_issue_victim_choice` |
| A chain of loads of 4 lines of an L1 set misses about 5 times per pass after a load of a fifth line of the set. | `ppu_issue_set_retention` |
| The same chain misses about 2 times per pass after a touch of a fifth line of the set. | `ppu_issue_set_retention` |
| 4 loads that do not wait for each other miss in turn after a pass that brings a fifth line, and each miss drops the next line that the pass loads. | `ppu_issue_set_retention` |
| 8 touches visit the same 8 lines of one L1 set on each pass, and 3 of the 8 lines stay from the pass before. | `ppu_issue_touch_reload` |
| The checks of the L1 by those touches come before their reloads return. | `ppu_issue_touch_reload` |
| In a chase through memory in line order, a load after those 8 touches, with no touch of its own line, takes 643 cycles per load. | `ppu_issue_touch_reload` |
| A load of a touched line after a hit and 7 touches that miss in its set costs what the 7 misses cost. | `ppu_issue_touch_hit_count` |
| After 3 hits and 5 misses, the load costs more than after 4 misses and less than after 7 misses. | `ppu_issue_touch_hit_count` |
| After 4 misses and then 4 hits on lines whose ways a reload took, the load costs about what the 4 misses cost. | `ppu_issue_touch_hit_count` |
| 1, 2, 4 and 8 touches of L2-held lines in a load's L1 set add 49, 96, 190 and 370 cycles per load to a chase through memory. | `ppu_issue_touch_set_pressure` |
| 8 such touches spread over 8 L1 sets add 70 cycles per load. | `ppu_issue_touch_set_pressure` |
| 6 such touches in the load's set add 367 cycles per load. | `ppu_issue_touch_set_pressure` |
| With one set hold for each touch, the issue model gives about 290 cycles per load for those 6 touches. | `ppu_issue_touch_set_pressure` |
| A load of an L2-held line in the chase's L1 set adds what one touch there adds, and a load and then a touch add what two touches add. | `ppu_issue_touch_set_forms` |
| An `ldarx` after 4 touches in its L1 set takes 182 cycles more than one after none. | `ppu_issue_touch_set_forms` |
| A load of a line from memory in the chase's L1 set adds 408 cycles per load, and an `ldarx` of an L2-held line there adds 77. | `ppu_issue_touch_set_holds` |
| A load of a line from memory in another L1 set adds 410 cycles per load. | `ppu_issue_touch_set_holds` |
| A load of an L2 line after one touch of a memory line in its L1 set adds about 437 cycles to a pass, and a load of an L2 line in another set adds 44. | `ppu_issue_touch_miss_wait` |
| A load of an L2 line in the L1 set of a demand load of a memory line takes 19 cycles longer than one in another set. | `ppu_issue_load_set_reload` |
| An `lswx` with a byte count of 0 brings the line at its address into the L1. | `ppu_issue_line_cross_waits` |
| An `ld` or an `lmw` whose bytes reach a flushed line waits for that line from memory. | `ppu_issue_line_cross` |
| With the second line in the L1, an `lmw` across two lines costs what it costs on one line. | `ppu_issue_line_cross` |

## L1 sectors

| Fact | Citation |
| --- | --- |
| The L1 data cache is built from sectors of 32 bytes. | [CBE-Handbook p:730 s:A.1.3.2] |
| The pipeline is flushed when a load across a sector reaches EX7, and the load is then refetched and split into microcode. | [CBE-Handbook p:730 s:A.1.3.2] |
| When a word of the split load still crosses, the load is flushed again and tried at byte granularity. | [CBE-Handbook p:730 s:A.1.3.2] |
| The microcode splits a load across a sector and merges the parts into one register. | [CBE-Handbook p:730 s:A.1.3.2] |
| The PPE flushes and refetches a store across a sector and splits it into microcode, as it does a load. | [CBE-Handbook p:730 s:A.1.3.2] |
| When a word of the split store still crosses, the PPE flushes the store again and tries it at byte granularity. | [CBE-Handbook p:730 s:A.1.3.2] |
| The microcode handles a floating-point doubleword store whose address is word-aligned but not doubleword-aligned. | [CBE-Handbook p:730 s:A.1.3.2] |
| An instruction that depends on a load that missed the L1 is flushed with all younger instructions, and dispatch stalls until the data is in the L1. | [CBE-Handbook p:319 s:10.7.2.1] |
| Table A-5 gives `ldx` 1 microword more than `ld`, split by word or by byte. | [CBE-Handbook p:730] [CBE-Handbook p:731] |
| Table A-5 gives `ldux` the same microword count as `ldx`. | [CBE-Handbook p:730] [CBE-Handbook p:731] |
| Table A-5 gives `ldu` 3 more microwords than `ld`, split by word or by byte. | [CBE-Handbook p:730] [CBE-Handbook p:731] |
| Table A-5 gives `ldbrx` the microword count of an `ldx` split by byte. | [CBE-Handbook p:731] |
| Table A-5 gives `std` 6 microwords by word and 18 by byte, and `stdx` only 18 by byte. | [CBE-Handbook p:731] |
| Table A-5 gives `stdbrx` the microword count of a `std` split by byte. | [CBE-Handbook p:731] |
| Table A-5 gives `stdu` 3 more microwords than `std`, split by word or by byte. | [CBE-Handbook p:731] |
| Table A-5 gives `stdux` the microword count of `std`. | [CBE-Handbook p:731] |
| Table A-5 gives `stfdu` 5 microwords, as `stfdux`. | [CBE-Handbook p:731] |
| Table A-5 gives `stfdux` and `stfdx` 5 microwords each. | [CBE-Handbook p:731] |
| Table A-5 gives `stwu` 11 microwords and `stwux` 10, and `sthu` 7, as `sthux`. | [CBE-Handbook p:732] |
| Table A-5 gives `stwux` and `stwbrx` 10 microwords each. | [CBE-Handbook p:732] |
| Table A-5 gives `sthux` 1 microword more than `sthx`. | [CBE-Handbook p:732] |
| A warm chase of `ld` at offset 92 or 124 of a node takes 54 cycles per iteration, and at offset 112 or 116 it takes 8. | `ppu_issue_line_cross` |
| The cost of an `ld` across a sector is the same whether or not the second sector is in the next line. | `ppu_issue_line_cross` |
| A warm chase of `ld` takes 54 cycles per iteration at sector offset 28, and 68 at sector offset 25 or 29. | `ppu_issue_sector_cross_load_forms` |
| A warm chase of `ldx` takes 56 cycles per iteration at sector offset 28, in nodes of one line or of two, and 70 at sector offset 25 or 29. | `ppu_issue_sector_cross_load_forms` |
| A warm chase of `ldux` takes 2 cycles per iteration less than the same chase of `ldx`, at sector offsets 28, 25 and 29. | `ppu_issue_sector_cross_ldux` |
| At sector offsets 28 and 25, a chase of `ldux` takes as many cycles as the chase of `ld; mr` at the same offset. | `ppu_issue_sector_cross_ldux` `ppu_issue_sector_cross_load_forms` |
| A chase of `ld; mr` at sector offset 29 takes 70 cycles per iteration, as the `ldux` chase does. | `ppu_issue_sector_cross_ldu_offsets` |
| A warm chase of `ldu; mr` takes 58 cycles per iteration at sector offset 28 and 72 at 25, against 56 and 70 for `ld; mr`. | `ppu_issue_sector_cross_load_forms` |
| A warm chase of `ldu; mr` takes 72 cycles per iteration at sector offsets 26, 27, 29, 30 and 31, against 70 for `ld; mr`. | `ppu_issue_sector_cross_ldu_offsets` |
| A chase of `ldbrx` takes 70 cycles per iteration at sector offsets 25, 26, 28, 29 and 31. | `ppu_issue_sector_cross_ldbrx` |
| An `ld` across a sector of a line the L2 holds costs 121 cycles per iteration more than an `ld` in one sector of that line. | `ppu_issue_touch_set_split` |
| The issue model's split and L2 load-use cycles give 89 of those 121 cycles. | `ppu_issue_touch_set_split` |
| A warm chase of `lwzx` at sector offset 29, 30 or 31 takes 62 cycles per iteration, whether or not a halfword of the split crosses. | `ppu_issue_sector_cross` |
| A warm chase of `lhzx; add` at sector offset 31 takes 58 cycles per iteration. | `ppu_issue_sector_cross` |
| A loop of one `std` takes 48.0 cycles per iteration at sector offset 28, and 58.0 at sector offset 25 or 29. | `ppu_issue_sector_cross_store_dforms` |
| An `std` at sector offset 28 between two `sync`s adds 51.7 cycles over an aligned `stw`; that `std` also crosses a line and a page. | `ppu_issue_page_cross_store` |
| A loop of one `stdx` takes 50.0 cycles per iteration at sector offset 28, and 60.0 at sector offset 25 or 29. | `ppu_issue_sector_cross_store_dforms` |
| A loop of `stdux; subf` takes 4 cycles per iteration more than the loop of `std`, at sector offsets 28 and 25. | `ppu_issue_sector_cross_store_dforms` |
| A loop of one `stdx` at sector offset 25, 26, 29 or 31 takes 60.0 cycles per iteration, as does an `stdbrx` at sector offset 28. | `ppu_issue_sector_cross_store_width` |
| A loop of `stdu; addi` takes 56.0 cycles per iteration at sector offset 28, and 66.0 at sector offset 25, 29, 30 or 31. | `ppu_issue_sector_cross_stdu` `ppu_issue_sector_cross_store_dforms` |
| A loop of `stdux; subf` takes 52.0 cycles per iteration at sector offset 28, and 62.0 at sector offset 25. | `ppu_issue_sector_cross_store_forms` |
| A loop of `stdux; subf` takes 62.0 cycles per iteration at sector offsets 26, 27, 29, 30 and 31. | `ppu_issue_sector_cross_store_forms_offsets` |
| A loop of `stwu; addi` at sector offset 29 takes 58.0 cycles per iteration. | `ppu_issue_sector_cross_store_dforms` |
| A loop of `sthu; addi` at sector offset 31 takes 54.0 cycles per iteration. | `ppu_issue_sector_cross_store_dforms` |
| A loop of `stfdu; addi` at sector offset 28 takes 54.0 cycles per iteration. | `ppu_issue_sector_cross_store_dforms` |
| At sector offsets 29 to 31, eight `stwu v,128(p)` or `stwu v,-128(p)`, each with an `addi` of another register after it, take 56.0 cycles per store. | `ppu_issue_sector_cross_stwu_follow` |
| Eight `stwx` with the same `addi` take 52.25 cycles per store, and `stwu` and `addi` take 5.0 away from a sector. | `ppu_issue_sector_cross_stwu_follow` |
| A loop of `stwu v,d(p); addi p,p,-d` takes 58.0 cycles per iteration at sector offsets 30 and 31. | `ppu_issue_sector_cross_stwu_follow` |
| A loop of `stwux; subf` at sector offset 29 takes 58.0 cycles per iteration, and a loop of one `stwbrx` takes 52.0. | `ppu_issue_sector_cross_store_forms` |
| A loop of `stwux; subf` takes 58.0 cycles per iteration at sector offsets 30 and 31. | `ppu_issue_sector_cross_store_forms_offsets` |
| A loop of `sthux; subf` at sector offset 31 takes 54.0 cycles per iteration, and a loop of one `sthbrx` takes 50.0. | `ppu_issue_sector_cross_store_forms` |
| A loop of `stfdux; subf` at sector offset 28 takes 54.0 cycles per iteration. | `ppu_issue_sector_cross_store_forms` |
| A loop of one `stwx` at sector offset 29, 30 or 31 takes 52.0 cycles per iteration, whether or not a halfword of the split crosses. | `ppu_issue_sector_cross_store_width` |
| A loop of one `sthx` at sector offset 31 takes 50.0 cycles per iteration. | `ppu_issue_sector_cross_store_width` |
| A loop of one `stfdx` at sector offset 28 takes 50.0 cycles per iteration. | `ppu_issue_sector_cross_store_width` |
| The sector costs a load behind 2 touches of its L1 set 85 cycles more than it costs a load that waits for no set. | `ppu_issue_touch_set_split` |
| Independent `ld` that each cross into a second line the L2 does not hold take one trip to memory each. | `ppu_issue_load_cross_machines` |
| In a loop of 128 `addi` after a touch of a memory line, a load across a sector of the touched line costs the sector 336 cycles per iteration; the issue model gives 320. | `ppu_issue_load_cross_hold` |
| A load across a sector that a store forwards to costs the sector 202 to 216 cycles per iteration; the issue model gives 93. | `ppu_issue_load_cross_hold` |

## The L2 cache

| Fact | Citation |
| --- | --- |
| The L2 cache is 512 KB. | [CBE-Handbook p:139 s:6.1.5] |
| A chase through a 256 KB ring that touches each line eight lines ahead takes 9.2 cycles per load. | `ppu_issue_touch_forms` |

## The L2 read-and-claim machines

| Fact | Citation |
| --- | --- |
| The L2's read-and-claim queues take its reloads and its store misses. | [CBE-Handbook p:140 s:6.1.5] |
| The PR field of the CIU_ModeSetup register limits the read-and-claim machines that prefetches use. | [CBE-Handbook p:143 s:6.1.5.6] |
| An RC state machine does not acknowledge a miss while the castout machine is busy, and the CIU reissues the access. | [CBE-Handbook p:143 s:6.1.5.6] |
| A castout machine can still work after its read-and-claim machine finishes. | [CBE-Handbook p:143 s:6.1.5.6] |
| Eight touches of memory lines add about the same cycles to a pass whose load from memory follows them as to a pass whose load of an L2 line does. | `ppu_issue_touch_miss_wait` |
| Six store misses right after six `dcbf` of lines the L2 does not hold take 1632 cycles per iteration; the issue model gives 1648. | `ppu_issue_flush_miss_machines` |
| A `sync` after a run of seven store misses takes about 382 cycles per iteration more than after six, less the same step of the run of hits; the issue model gives 381. | `ppu_issue_store_miss_machines` |
| A load miss after six store misses takes about 243 cycles per iteration more than after five. | `ppu_issue_load_miss_machines` |
| Without `PPU_LOAD_MISS_RC_FULL_STORE_CYCLES`, the issue model gives 114 cycles for that step. | `ppu_issue_load_miss_machines` |
| A `sync` after 8 load misses takes about 287 cycles per iteration more than after 6. | `ppu_issue_load_miss_machines` |
| With an `lwsync` after the stores, a loop of seven `dcbf` of lines the L2 does not hold takes 96 cycles per iteration more than a loop of six, and a loop of thirteen 96 more than a loop of twelve. | `ppu_issue_store_hit_machines` |
| With a `sync` after the stores, each of those two steps is 110 cycles per iteration. | `ppu_issue_store_hit_machines` |
| With no wait for a read-and-claim machine, the issue model gives 62 cycles for each of those `lwsync` steps. | `ppu_issue_store_hit_machines` |
| A pair of store misses in an L2 congruence class, after two `dcbf` of modified lines in it before a `sync`, takes 135 to 176 cycles per iteration more with any instruction between the `sync` and the stores. | `ppu_issue_store_class_sep` |
| Up to 96 dependent `addi` between the `sync` and that pair cost nothing more, and each `addi` past that costs about 2 cycles. | `ppu_issue_store_class_race` |
| A third store miss behind the pair adds 169 cycles per iteration of a `sync` loop. | `ppu_issue_store_class_queue` |
| In the `lwsync` loops, the pair runs fast with up to two `nop` between the `sync` and the stores, and slow with three. | `ppu_issue_store_class_race` |
| The pair runs fast after a flush of A, B, A' and slow after A, A', B. | `ppu_issue_store_class_race` |
| A `sync` after the seventh and the thirteenth store miss of a run takes one more fetch. | `ppu_issue_store_miss_machines` |
| A `sync` after a pair of store misses in one congruence class takes one more fetch than after a pair in two classes. | `ppu_issue_store_miss_machines` |
| With no `sync` between them, a store miss waits for the read-and-claim machine of an earlier `dcbf` of a line the L2 does not hold, when the store's line is in that `dcbf`'s congruence class. | `ppu_issue_flush_miss_machines` |
| With no `sync` between them, a store miss waits for a free machine when such `dcbf` instructions hold all six. | `ppu_issue_flush_miss_machines` |
| A `sync` between six `dcbf` and six store misses to the same lines costs 260 cycles per iteration. | `ppu_issue_flush_miss_machines` |
| With a hold of the L2 store queue behind each `dcbf`, the issue model gives 112 cycles for that `sync`. | `ppu_issue_flush_miss_machines` |
| With any instruction between a `sync` and the stores, a store miss behind a wait for an earlier store miss in its congruence class adds 26 to 52 cycles per iteration. | `ppu_issue_store_class_sep` |
| In the same setting, a store miss behind such a wait adds 7 to 35 cycles per iteration, and 27 to 48 when the wait is for the sibling's store. | `ppu_issue_store_class_lockstep` |
| Behind six more `dcbf` of other classes, the pair still runs fast after a flush of A, B, A' and slow after A, A', B. | `ppu_issue_store_class_flush_count` |
| After a flush of A, A', B, the pair runs slow behind a `sync` and fast behind an `lwsync`, an `eieio` or no barrier. | `ppu_issue_store_class_barrier_kind` |
| A store miss alone takes 1778 cycles per iteration, and after one load or touch miss of another line about 2170. | `ppu_issue_load_miss_machines` |
| Six load misses take 1759 cycles per iteration, and six load misses and then a store miss 2086. | `ppu_issue_load_miss_machines` |
| Eight load misses take 2046 cycles per iteration, and eight load misses and then a store miss 2050. | `ppu_issue_load_miss_machines` |
| A load miss alone takes 1762 cycles per iteration, and after five store misses 1987. | `ppu_issue_load_miss_machines` |
| Beside a sibling that touches memory lines, a load from memory with no touch before it takes about 100 cycles per pass more than beside a sibling of `addi`. | `ppu_issue_touch_sibling_limit` |
| The issue model fits the touch timing of these captures only when the touches take all six machines. | `ppu_issue_touch_run_loads` `ppu_issue_touch_flush` |
| A `sync` after 4 stores that each cross into a second line the L2 does not hold waits a round more than after 3, as after 8 store misses of one line each. | `ppu_issue_store_cross_machines` |
| A load of a line in the class of either line of an `ld` across two missing lines makes the `sync` after them wait for a second fetch. | `ppu_issue_load_cross_class` |
| With the first line of that `ld` in the L2, only a load in the class of the second line makes the `sync` wait for a second fetch. | `ppu_issue_load_cross_class` |

## Memory

| Fact | Citation |
| --- | --- |
| A chase over a shuffled 8 MB ring takes 443.1 cycles per load. | `ppu_issue_timing` |
| A store that misses the L2 makes the PPE read the line from memory on the EIB, as a load that misses does. | [CBE-Handbook p:208 s:8.4.1.1] |
| A `sync` after a `stw` to a flushed line takes 312 cycles per iteration more than after a `stw` to a line the L2 holds. | `ppu_issue_page_cross_store` |
| A load of a memory line costs a pass with an L1 hit and a multiply chain 433 to 439 cycles more in a 4 KB block that the data ERAT does not hold. | `ppu_issue_touch_block_load` |
| The same load costs 408 to 411 cycles after a touch or a `dcbz` of another line of its block, and 424 after the `dcbz` in the first of the capture's four rounds. | `ppu_issue_touch_block_load` |
| The same load costs 409 to 411 cycles in the block that the touch of the pass before used. | `ppu_issue_touch_block_load` |

## The data ERAT

| Fact | Citation |
| --- | --- |
| Each main-storage access passes through an ERAT. | [CBE-Handbook p:81 s:4.2.4.1] |
| A load or store that misses the ERAT flushes all later instructions while the ERAT reloads the translation. | [CBE-Handbook p:82 s:4.2.4.2] |
| The PPE flushes the younger instructions 10 cycles past IS2, and holds dispatch until the ERAT reloads. | [CBE-Handbook p:319 s:10.7.2.3] |
| An I-ERAT miss takes 11 cycles to translate in the MMU, and the D-ERAT works much the same. | [CBE-Handbook p:82 s:4.2.4.1] |
| The PPE allows one outstanding D-ERAT miss. | [CBE-Handbook p:319 s:10.7.2.3] |
| The load-store unit translates the address of an `icbi` through the data ERAT. | [CBE-Handbook p:145 s:6.1.6.1] |
| The next four rows give the cycles that an access in a 4 KB block that the ERAT does not hold adds to a pass of an L1-hit chain, against the same access in a block that the ERAT holds. | `ppu_issue_derat_access` `ppu_issue_derat_memory` |
| A load of an L1 line, on the chain, adds 30 cycles. | `ppu_issue_derat_access` |
| A load of an L2 line, on the chain or off it, adds 24 cycles, and a store to an L2 line adds 23. | `ppu_issue_derat_access` |
| A store to an L1 line adds 23 cycles. | `ppu_issue_derat_memory` |
| A load of a line no cache holds, whose result nothing uses, adds 26 cycles, and a store to a line no cache holds adds 28. | `ppu_issue_derat_memory` |
| The base loops of those last two accesses miss the ERAT once in 32 passes, and a miss of each access costs about 27.0 and 29.3 cycles. | `ppu_issue_derat_memory` |
| A load of RSX local memory adds 27 in a 4 KB block that the ERAT does not hold. | `ppu_issue_derat_inhibited` |
| With `PPU_DERAT_MISS_CYCLES` after the trip of each load that misses the L2, the replays of the chases through memory take 30 to 163 cycles per iteration more than the console. | `ppu_issue_line_cross` `ppu_issue_touch_flush` `ppu_issue_vscr_miss` |
| A touch of a memory line in a 4 KB block that no touch before used adds 30 cycles to a pass of an L1-hit chain, in the chain's L1 set or in a set that no load uses. | `ppu_issue_touch_page` |
| A touch of a memory line 256 bytes after the touch before adds 4 cycles to the pass. | `ppu_issue_touch_page` |
| A load of an L2 line in a new 4 KB block takes 24 cycles more than in a block that the ERAT holds. | `ppu_issue_touch_page` |
| A touch of a memory line in a new block adds 32 cycles, and a load that hits the touch's L1 set before the reload returns adds 1. | `ppu_issue_victim_choice` |
| A touch that a caching-inhibited page cancels adds 30 cycles to a pass of an L1-hit chain, also in a block that the touch of an earlier pass used. | `ppu_issue_derat_inhibited` `ppu_issue_derat_inhibited_pairs` |
| A cancelled touch after a caching-inhibited store to its block adds nothing. | `ppu_issue_derat_inhibited` `ppu_issue_derat_inhibited_pairs` |
| A cancelled touch and then a store to its block add 30 cycles when the ERAT does not hold the block, and nothing when it does. | `ppu_issue_derat_inhibited` `ppu_issue_derat_inhibited_pairs` |
| Two cancelled touches of one block add 60 cycles and three add 91, whether or not earlier passes used the block. | `ppu_issue_derat_cancelled_touch` |
| A store and then two cancelled touches of its block add 30 cycles when the ERAT does not hold the block, and nothing when it does. | `ppu_issue_derat_cancelled_touch` |
| A cancelled touch, a store and a cancelled touch of one block add 30 cycles when the ERAT does not hold the block, and nothing when it does. | `ppu_issue_derat_cancelled_mixed` |
| Two of the last three loops of `ppu_issue_derat_inhibited_pairs` time two cancelled touches of one block and give 33 and 61 cycles. | `ppu_issue_derat_inhibited_pairs` |
| The third of those loops runs the capture's base loop again and takes 38 cycles more than at first. | `ppu_issue_derat_inhibited_pairs` |
| An `ld` across a 4 KB block boundary adds 119 cycles to a pass of an L1-hit chain when the ERAT holds neither block, against the same access when it holds both. | `ppu_issue_derat_memory` |
| Three plain loads that miss the ERAT add 60 cycles together. | `ppu_issue_derat_cross` |
| One missing block of a crossing `ld` adds 50 cycles to the pass, the first block or the second alike, and a crossing `ld` that misses both adds 94. | `ppu_issue_derat_cross` |
| Each of `dcbz`, `dcbf`, `dcbst` and `icbi` in a 4 KB block that the ERAT does not hold adds 32 cycles to a pass of an L1-hit chain, and a touch of the same block right after it adds nothing more. | `ppu_issue_derat_cacheops` |
| A store to RSX local memory in a block that the ERAT does not hold adds 31 cycles, and a second store to its block adds nothing more. | `ppu_issue_derat_inhibited` `ppu_issue_derat_inhibited_pairs` |
| The time of a load of RSX local memory moves by tens of cycles with the address. | `ppu_issue_derat_inhibited` |
| Loads of two 4 KB blocks of one ERAT class in turn miss the ERAT beside a sibling thread that loads a third block of the class, or one of the two blocks. | `ppu_issue_derat_shared` |
| The same loads hit the ERAT beside a sibling thread that loads a block of another class. | `ppu_issue_derat_shared` |
| An `mfvscr` or a `sync` after an `stfd` in a block that the ERAT does not hold takes 5 and 2 cycles more than after an `stfd` in a block that it holds. | `ppu_issue_derat_store_drain` |
| After an `std` in such a block, the `mfvscr` and the `sync` take 25 and 24 cycles more. | `ppu_issue_derat_store_drain` |
| A younger `mffs` takes 20 cycles more after such an `stfd` and 24 more after such an `std`. | `ppu_issue_derat_store_drain` |

## The data prefetch engine

| Fact | Citation |
| --- | --- |
| The data-prefetch engine requests one cache line at a time. | [CBE-Handbook p:146 s:6.1.6.2] |
| The data prefetch engine holds 8 `dcbt` instructions. | [CBE-Handbook p:134 s:6.1.2.2] |
| A chase through an 8 MB ring that touches each line eight lines ahead takes 279.0 cycles for four loads, and with `dcbtst` 285.0. | `ppu_issue_touch_flush` |
| The same chase with no touch takes 403 cycles per load. | `ppu_issue_touch_flush` |
| Eight touches of memory lines in other L1 sets add 69 and 78 cycles to a pass that loads none of their lines. | `ppu_issue_touch_load_wait` |
| One such touch adds at most 5 cycles. | `ppu_issue_touch_load_wait` |
| The same eight touches with no load after them add nothing to the pass. | `ppu_issue_touch_miss_wait` |
| A pass of 4 or 8 touches of memory lines in a row costs less than 100 cycles more than a pass with no touch. | `ppu_issue_touch_run` |
| A pass of 10 such touches costs about 370 cycles more than a pass of 8. | `ppu_issue_touch_run` |
| A pass of 128 such touches costs 4942 cycles more than a pass of 10. | `ppu_issue_touch_run` |
| A pass of 128 such touches costs 3995 cycles more than a pass of 32. | `ppu_issue_touch_run_loads` |
| The 128 touches hold the thread about 5450 cycles, and a load of an L1 line after them adds about 3790 cycles more. | `ppu_issue_touch_run_loads` |
| The last of the 128 requests goes about 9240 cycles after the first, about 73 cycles per request. | `ppu_issue_touch_run_loads` |
| The figures of `ppu_issue_touch_run` and `ppu_issue_touch_run_loads` take, for each count of touches, the faster of the two rounds' fastest runs. | `ppu_issue_touch_run` `ppu_issue_touch_run_loads` |
| A chase that sends two touches to memory for each load loses none of them. | `ppu_issue_touch_forms` |
| No touch of 33 in a pass is lost. | `ppu_issue_reload_return` |
| A load of an L2 line in another L1 set, 0, 32 or 128 instructions after eight touches of memory lines, gives passes of 1681 to 1687 cycles. | `ppu_issue_touch_miss_wait` |
| At distance 0, that pass takes about 465 cycles more than a pass with one touch. | `ppu_issue_touch_miss_wait` |
| 16 touches of memory lines in one L1 set add about 680 cycles to a pass of 8 touches there. | `ppu_issue_touch_set_run_memory` |
| 16 touches of memory lines spread over L1 sets add about 750 cycles to a pass of 8. | `ppu_issue_touch_set_run_memory` |
| 16 touches in one L1 set, all but one of which find their lines in the L2, add about 340 cycles to a pass of 8. | `ppu_issue_touch_set_run` |
| A load of an L1 line after a run of 128 touches adds about 4000 cycles to the pass, whether 0 or 800 dependent `mulld`, or 2000 no-ops, come between the run and the load. | `ppu_issue_touch_run_distance` |
| After a run of 32 touches, the same load adds 335 to 470 cycles at each distance. | `ppu_issue_touch_run_distance` |
| A load of the last touched line after 800 dependent `mulld` adds about 3950 cycles to a pass of 128 touches. | `ppu_issue_touch_run` |
| For a load right after a run of 9 touches with one touch that found the touch queue full, the issue model gives more cycles than the console takes. | `ppu_issue_reload_return` |
| A ninth touch after 8 touches adds about 350 cycles to a pass, and about 425 after a `dcbf` of the first touched line. | `ppu_issue_touch_kill_entry` |
| In a chase through memory in line order, a touch and then a load of its line take 420.2 cycles per load. | `ppu_issue_touch_reload` |
| A touch and then a load of its line in the same chase take 420.5 cycles per load. | `ppu_issue_touch_again` |
| A `dcbt` with TH = '1000' or '1010' touches no line. | `ppu_issue_touch_forms` |
| A `dcbt` with TH = '0001' touches its line as TH = '0000' does. | `ppu_issue_touch_forms` |
| A `dcbtst` with TH = '1010' touches its line as TH = '0000' does. | `ppu_issue_touch_forms` |

## The table lookup of a touch

| Fact | Citation |
| --- | --- |
| A touch acts like a load for the cache hierarchy and the TLB, with the exceptions in this section. | [CBE-Handbook p:145 s:6.1.6.2] |
| A segment or page fault cancels a touch, and the touch takes no interrupt. | [CBE-Handbook p:145 s:6.1.6.2] |
| A touch that misses the TLB in hardware table-lookup mode reloads the TLB and sets the R bit of the entry that the search matches. | [CBE-Handbook p:145 s:6.1.6.2] |
| A page that the page protection refuses, a caching-inhibited page or a guarded page cancels a touch, and the touch reloads no cache. | [CBE-Handbook p:145 s:6.1.6.2] |

## Data-cache block flushes

| Fact | Citation |
| --- | --- |
| `dcbf` can complete before the operation it causes completes. | [CBE-Handbook p:147 s:6.1.6.5] |
| A `dcbf` makes all caches of all processor elements write a modified copy of the line back and invalidate it. | [CBE-Handbook p:147 s:6.1.6.5] |
| A chase through a 16 KB ring that flushes each line before its load takes 471 cycles per load; each load hits the data ERAT and reaches memory. | `ppu_issue_touch_flush` |
| A chase through a 16 KB ring that stores each line back before its load takes 8 cycles per load. | `ppu_issue_touch_flush` |
| A chase through a 16 KB ring that stores to each line and then flushes it before its load takes 785 cycles per load; each load hits the data ERAT and reaches memory. | `ppu_issue_touch_forms` |
| A chase through a 16 KB ring that stores to each line and then stores it back before its load takes 58 cycles per load, and with no `dcbst` 14. | `ppu_issue_touch_forms` |
| A loop of `sync` and a load takes 270.9 cycles per iteration, and with a `dcbf` of a line that no access of the loop reaches before the `sync`, 381.1. | `ppu_issue_page_cross_alias` |
| A `dcbf` of a line the L2 holds adds no such wait. | `ppu_issue_page_cross_alias` |
| An `lwsync` right after a `dcbf` of a line the L2 does not hold takes 194.38 cycles per iteration, and alone 181.88. | `ppu_issue_dcbf_miss_sync` |
| An `isync` right after such a `dcbf` takes 190.62 cycles per iteration, and alone 178.12. | `ppu_issue_dcbf_miss_sync` |
| Such a `dcbf` adds 12.5, 8.1, 4.4, 0.6 and 0 cycles to an `lwsync` with 0, 2, 4, 6 and 8 dependent `addi` between them. | `ppu_issue_dcbf_miss_barrier_near` |
| Such a `dcbf` adds no cycles to an `lwsync` or an `isync` with 20 or more `addi` between them. | `ppu_issue_dcbf_miss_barrier_gap` |

## The store queues

| Fact | Citation |
| --- | --- |
| The store queue of the CIU's store subunit has 8 entries of 16 bytes, and the store queue of the L2 has 8 entries of 64 bytes. | [CBE-Handbook p:134 s:6.1.2.2] |
| The L2 store queue takes requests that are not stores, such as a `dcbz`, and does not gather them. | [CBE-Handbook p:143 s:6.1.5.7] |
| The L2 store queue unloads first in, first out. | [CBE-Handbook p:144 s:6.1.5.7] |
| Each loop flushes lines the L2 does not hold, runs a `sync`, and stores to lines the L2 holds; the loop of six lines takes 46 cycles per iteration more than the loop of one with an `lwsync` after the stores, and 100 with a `sync`. | `ppu_issue_store_hit_machines` |
| Each loop first flushes the lines it stores to; with no `sync` before the stores, the loop of six lines takes 207 cycles per iteration more than the loop of one. | `ppu_issue_flush_miss_machines` |
| The issue model gives 226 cycles for that step with no L2 request for those `dcbf`. | `ppu_issue_flush_miss_machines` |
| With a flush of the stored lines, a `sync`, the stores and a `sync`, the loop of six lines takes 127 cycles per iteration more than the loop of one; the issue model gives 134. | `ppu_issue_store_miss_machines` |
| With a `sync` between the flush of other lines and the stores, the loop of six lines takes 182 cycles per iteration more than the loop of one; the issue model gives 184. | `ppu_issue_flush_miss_machines` |
| 32 independent `addi` after an `std` and an `ld` of the same doubleword take 63.0 to 64.8 cycles per iteration, and alone 33.2 to 34.5. | `ppu_issue_load_hit_store` |
| The `stmw` and `lmw` pairs of 4, 8 and 16 words on one line take 85.94, 139.34 and 174.53 cycles per iteration. | `ppu_issue_multiple` |
| With `PPU_STORE_DRAIN_CYCLES`, the issue model gives 82, 120 and 196 cycles for those pairs. | `ppu_issue_multiple` |
| 1 to 6 back-to-back 128-byte `stmw r0` (8 entries each) take 72 to 78 cycles per store. | `ppu_issue_store_queue_full` |
| With `PPU_STORE_SLOT_DRAIN_CYCLES`, the issue model gives 74.5 cycles per store for those loops, and with `PPU_STORE_DRAIN_CYCLES` 151. | `ppu_issue_store_queue_full` |
| The two threads share the L2 store queue. | [CBE-Handbook p:131 s:6.1] |
| 32 `std` two to a 16-byte block take 90 cycles per iteration, and 32 `std` one to a block take 253. | `ppu_issue_store_queue_drain` |
| 16 `std` and a load of the first one's bytes take 49 cycles per iteration, and with 17 `std` 52. | `ppu_issue_store_queue_full` |
| An `stw`, 96 `addi`, an `stw` to the same 16-byte block and a load of the first word take 100 cycles per iteration. | `ppu_issue_store_gather_hit` |
| With the second `stw` to another line, the same loop takes 103 cycles per iteration. | `ppu_issue_store_gather_hit` |
| A load of bytes in a stored 16-byte block that no store wrote takes 8 cycles per iteration, as a load of a line that no store writes does. | `ppu_issue_store_gather_hit` |
| An `lwz` of the first word of an 8-word `stmw` takes 71 cycles per iteration. | `ppu_issue_multiple` |
| With a wait for the second entry of the `stmw` too, the issue model gives 100 cycles for that loop. | `ppu_issue_multiple` |
| Three stores to other lines before or after the store to the loaded line add at most 3 cycles to a 46-cycle chain. | `ppu_issue_load_hit_store` |

## Caching-inhibited accesses

| Fact | Citation |
| --- | --- |
| Imprecise machine checks perform better for caching-inhibited loads. | [CBE-Handbook p:248 s:9.5.2] |
| With precise machine checks enabled, a caching-inhibited load blocks the instructions after it at dispatch until its data returns. | [CBE-Handbook p:305 s:10.4.2] |
| Read and write commands to an IOIF go out on it in the order they are performed on the EIB. | [CBE-Handbook p:189 s:7.7.2.1] |
| A load of RSX local memory whose result feeds a multiply chain adds 1583.5 cycles to a pass. | `ppu_issue_touch_inhibited_wait` |
| A pass with a load of RSX local memory whose result nothing uses takes 1563 to 1614 cycles, by the load's address, and the pass alone takes 576. | `ppu_issue_derat_inhibited` |
| The trip of such a load plus the pass alone is about 2160 cycles. | `ppu_issue_derat_inhibited` `ppu_issue_touch_inhibited_wait` |
| A load of RSX local memory issued after a store there and 32 independent `addi` costs a pass 524 and 555 cycles more in two runs than the same load with no store before it, 540 on average. | `ppu_issue_inhibited_store_pending` |
| A pass with a load of RSX local memory and then an `eieio` takes 1681.9 and 1699.0 cycles in two runs. | `ppu_issue_inhibited_store_order` |
| The same load alone, in a block the data ERAT holds, takes 1564.6 and 1564.4 cycles in two runs. | `ppu_issue_inhibited_store_order` |
| A store of RSX local memory adds 146 cycles to a `sync` after it, against the `sync` alone. | `ppu_issue_inhibited_store_done` |
| A load of RSX local memory costs 489 to 523 cycles more after 1, 2 or 4 touches of memory lines. | `ppu_issue_touch_inhibited_count` |
| After 8 touches of memory lines and 200 independent instructions, that load costs 727 cycles more. | `ppu_issue_touch_inhibited_count` |
| After 8 touches of memory lines, a load of RSX local memory costs 940 cycles more. | `ppu_issue_touch_inhibited_wait` |
| A store of RSX local memory held behind an outstanding load there adds 151 cycles to a `sync` after it. | `ppu_issue_inhibited_store_pending` |
| An `eieio` between a load and a store of RSX local memory takes the store's cost away. | `ppu_issue_inhibited_store_order` |
| The store's cost does not change with 0 to 512 independent `addi` between the load and the store. | `ppu_issue_inhibited_store_gap` |
| A store of RSX local memory issued while a load there is out adds 29 cycles to a pass when the data ERAT holds both blocks. | `ppu_issue_derat_inhibited` |

## Storage barriers

| Fact | Citation |
| --- | --- |
| The IU holds a `sync` at issue until all queues and pipelines drain, and the `sync` then forces older stores out of the store queues. | [CBE-Handbook p:722 s:A.1.2] |
| An `lwsync` drains and forces older stores out of the store queues as a `sync` does, and its broadcast onto the EIB does not block. | [CBE-Handbook p:722 s:A.1.2] |
| The IU holds an `isync` at issue until all queues and pipelines drain, and flushes when it completes. | [CBE-Handbook p:723 s:A.1.2] |
| A `bdnz` loop of `sync` takes 230, 223 and 232 cycles per iteration in the three captures. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_forms` `ppu_issue_barrier_smt` |
| A loop of `std; sync` takes 265, 269 and 265 cycles per iteration in the three captures. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_forms` `ppu_issue_barrier_smt` |
| A loop of `lwsync` takes 56, 52 and 52 cycles per iteration in the three captures. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_forms` `ppu_issue_barrier_smt` |
| A loop of `std; lwsync` takes 70, 63 and 63 cycles per iteration in the three captures. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_forms` `ppu_issue_barrier_smt` |
| A loop of `isync` takes 52 cycles per iteration, and 48 in the third capture. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_smt` |
| A loop of `std; isync` takes 70 cycles per iteration. | `ppu_issue_fp_store_drain` |
| The fastest run of the same loop moves between the three captures. | `ppu_issue_fp_store_drain` `ppu_issue_barrier_forms` `ppu_issue_barrier_smt` |
| In a thread with no load or store, a `sync` and 256 `addi` take 3072 cycles per iteration beside a sibling whose `dcbf` and stores miss the L2, and 963 beside a sibling of `addi`. | `ppu_issue_sync_sibling` |
| The 256 `addi` with no `sync` take 723 and 738 cycles per iteration beside the same two siblings. | `ppu_issue_sync_sibling` |
| A store miss adds about 325 cycles to a `sync` and none to an `lwsync`. | `ppu_issue_store_miss_barriers` |
| A store miss adds 2 cycles to a loop with an `eieio` after the store, and 324 to the same loop with a `sync`. | `ppu_issue_store_miss_eieio` |
