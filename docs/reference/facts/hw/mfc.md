# The MFC

The facts of the memory flow controller of an SPE: its commands, its
SPU command queue, its atomic status and its transfer times. The facts
come from captures of the reference console, a CECH-2001A at 4.93 CEX,
committed under `tests/micro/spu/<capture>/ps3/cech20-cex-493/`, and
from the CBE documents. The items that point here are in
`cellgov_ps3_abi::hw::spu`, `cellgov_ps3_abi::hw::spu_mfc` and
`cellgov_ps3_abi::hw::mfc_timing`. [../README.md](../README.md) gives
the form of a page.

## `MFC_RdAtomicStat`

| Fact | Citation |
| --- | --- |
| After a getllar, the status reads `MFC_ATOMIC_STAT_G` alone. | `spu_tables` |
| After a putllc that keeps its reservation, the status reads 0. | `spu_tables` |
| After a putlluc, the status reads `MFC_ATOMIC_STAT_U` alone. | `spu_tables` |

## The SPU command queue

| Fact | Citation |
| --- | --- |
| Each MFC has a 16-entry SPU command queue. | [CBE-Handbook p:528 s:19.4.3.2] |
| The `rchcnt` of `MFC_Cmd` on an idle raw SPU reads 16. | `spu_tables` |

## The SL1 storage control commands

| Fact | Citation |
| --- | --- |
| The CBE has no SL1. | [CBE-Handbook p:151 s:6.2.2.4 Table 6-1] |
| On the CBE, sdcrt and sdcrtst are nops, and sdcrz, sdcrst and sdcrf act on the atomic cache. | [CBE-Handbook p:151 s:6.2.2.4 Table 6-1] |
| The five storage control forms complete under their tag on a raw SPU's queue. | `spu_reserved_access` |
| Of the storage control forms, only sdcrz changes bytes: it zeroes its 128-byte block. | `spu_reserved_access` |

## `MFC_COMMANDS`

| Fact | Citation |
| --- | --- |
| From one raw SPU's queue, the nine put and get forms that need no list move their bytes. | `spu_tables` |
| Every SPU-queue form that needs no list runs as `MFC_COMMANDS` describes it. | `spu_tables` `spu_reserved_access` |
| From one raw SPU's queue, barrier, mfceieio, mfcsync and putqlluc complete under their tag. | `spu_tables` |
| From one raw SPU's queue, getllar, putllc and putlluc complete with their atomic status. | `spu_tables` |
| The `spu_dma_list` capture holds the list forms. | `spu_dma_list` |
| The `spu_thread_window_slots` capture holds sndsig. | `spu_thread_window_slots` |
| No probe sends a proxy-only form or a reserved opcode. | `spu_tables` `spu_reserved_access` `spu_dma_list` `spu_thread_window_slots` |
| The MFC stops on an error when it refuses an SPU-queue command. | `tests/micro/console_crashes.md` |
| A raw SPU destroyed while its MFC is stopped on an error takes the console down. | `tests/micro/console_crashes.md` |

## The transfer times

| Fact | Citation |
| --- | --- |
| The `spu_dma_timing` capture reads each run from the SPU decrementer, from the command's issue to its tag group's completion. | `spu_dma_timing` |
| The SPU decrementer runs at the time-base frequency, 79.8 MHz. | `spu_dma_timing` |
| One SPU alone moves a get's bytes at about 177 per time-base tick. | `MFC_GET_LINE_TB_SUM` |
| One SPU alone moves a put's bytes at about 286 per time-base tick. | `MFC_PUT_LINE_TB_SUM` |

## The shared bus

| Fact | Citation |
| --- | --- |
| One SPU's 16 KB get beside 2 to 5 SPUs that stream 16 KB gets takes the latency of a get alone plus its share of 323 to 338 bytes per tick. | `spu_dma_contention` |
| Each 128-byte element of a list of up to sixteen elements adds 1.43 ticks. | `spu_dma_contention` |
| The bytes of a 128-byte element take 0.72 ticks at a get's rate. | `MFC_GET_LINE_TB_SUM` |
