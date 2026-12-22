# The PS3 user-process address space

The facts of the address map of a PS3 game process: the primary and
child stacks, the RSX and SPU windows and the image pages. They come
from captures of the reference console. The items that point here are
in `cellgov_ps3_abi::hw::address_space`, which holds CellGov's own
layout beside them. [../README.md](../README.md) gives the form of a
page.

## `PS3_PRIMARY_STACK_ENTRY_RESERVE`

| Fact | Citation |
| --- | --- |
| On the reference console the primary thread's entry r1 is `PS3_PRIMARY_STACK_ENTRY_RESERVE` bytes below the top of the primary stack. | `ppu_entry_argv` `ppu_entry_r1_queries` |
| The one-argument block that LV2 places at the top of the primary stack lies above the entry r1. | `ppu_entry_argv` `ppu_entry_r1_queries` |
| In `main` of the stack probes, r1 is 0x3B0 below the top of the stack for every declared size. | `tests/micro/lv2/lv2_process_stack_*` |
| In `main` of the stack probes, r1 is 0x190 below the entry r1. | `tests/micro/lv2/lv2_process_stack_*` |

## `PS3_CHILD_STACKS_BASE`

| Fact | Citation |
| --- | --- |
| The captured process has the default 64 KiB primary stack. | `lv2_address_space` |
| Each of four threads, created and joined in turn, gets its stack at the same address, 0x2000 above the end of the primary stack. | `lv2_address_space` |

## The primary stack size

| Fact | Citation |
| --- | --- |
| The reference console gives a declared 0x800 or 0xC00 the `PS3_PRIMARY_STACK_SIZE_DEFAULT`. | `tests/micro/lv2/lv2_process_stack_*` |
| The reference console gives a declared 0x1800 a 0x2000 stack. | `tests/micro/lv2/lv2_process_stack_*` |
| A declared 0x10, which some tables read as a 32 KiB size code, gets a 64 KiB stack. | `lv2_process_stack_sentinel` |
| A declared 0x40, which some tables read as a 128 KiB size code, gets a 64 KiB stack. | `lv2_process_stack_sentinel_128k` |

## `PS3_RSX_IOMAP_BASE`

| Fact | Citation |
| --- | --- |
| The IO window that libgcm reports is the game's own host buffer, which `sys_memory_allocate` gives. | `lv2_rsx_answers` |
| The captured host buffer is at `0x5000_0000`. | `lv2_rsx_answers` |
| The reference console refuses a game's raw `sys_rsx_context_iomap` (672). | `lv2_rsx_answers` |
| A 64 KiB page at `PS3_RSX_IOMAP_BASE` is mapped before any RSX call. | `lv2_process_layout` `lv2_address_space` |
| No capture holds the contents of that page. | `lv2_process_layout` `lv2_address_space` |

## `PS3_RSX_BASE`

| Fact | Citation |
| --- | --- |
| Once a context is allocated, RSX local memory is mapped at `PS3_RSX_BASE`: `0xEA0_0000` bytes in 1 MiB pages, read-write. | `lv2_address_space` |
| A word written to RSX local memory reads back. | `lv2_address_space` |
| Before a context is allocated, nothing is mapped at `PS3_RSX_BASE`. | `lv2_process_layout` |
| A `dcbz` at `0xC000_0040` stops the game process at the instruction, as an alignment interrupt does. | `ppu_may_trap_rsx_window` |
| A misaligned `lwz` at `0xC000_0081` stops the game process at the instruction. | `ppu_may_trap_rsx_lwz` |
| A misaligned `stw` at `0xC000_0081` stops the game process at the instruction. | `ppu_may_trap_rsx_stw` |
| An `lmw`, `lswi`, `lha` or `lwarx` at `0xC000_0040` stops the game process at the instruction. | `ppu_may_trap_rsx_lmw` `ppu_may_trap_rsx_lswi` `ppu_may_trap_rsx_lha` `ppu_may_trap_rsx_lwarx` |
| A word-aligned `lfd` or an `lvlx` at `0xC000_0044` stops the game process at the instruction. | `ppu_may_trap_rsx_lfd` `ppu_may_trap_rsx_lvlx` |
| None of the stopped runs ends, and none has a capture. | the `ppu_may_trap_rsx_*` probes |
| An aligned `lwz`, `ld`, `lhz`, `lfd`, `stw`, `std` or `lbz` in RSX local memory runs to completion. | `ppu_rsx_aligned_access` |

## `PS3_SPU_RESERVED_BASE`

| Fact | Citation |
| --- | --- |
| The windows of a raw SPU are at `PS3_SPU_RESERVED_BASE` plus `id * 0x10_0000`. | `spu_raw_window_modes` |
| The SPU thread windows start at `0xF000_0000`. | `spu_thread_window_slots` `spu_ls_alias` |
| An aligned `stw` into the local store of a raw SPU completes. | `spu_raw_window_span` |
| A `std` four bytes past a doubleword in the local store of a raw SPU ends the thread at the store and changes no local-store byte. | `spu_raw_window_span` |
| A `std` that runs from the window of one raw SPU into the window of the next ends the thread at the store and changes no local-store byte. | `spu_raw_window_span` |
| An aligned or misaligned `lwz` ends the thread at a raw SPU stride with no raw SPU. | `ppu_spu_reserved_loads` |
| An aligned or misaligned `lwz` ends the thread at an SPU thread window slot with no thread group. | `ppu_spu_reserved_loads` |

## `PS3_IMAGE_PAGE_SIZE`

| Fact | Citation |
| --- | --- |
| The reference console refuses an SPU put at offset 0xF80 of the page that holds a read-only segment of 0x1A0 bytes. | `spu_mfc_segment_access` |
| The reference console refuses an SPU put at offset 0xFF80 of that page. | `spu_mfc_segment_access` |
