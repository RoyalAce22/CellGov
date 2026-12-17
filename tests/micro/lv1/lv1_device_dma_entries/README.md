# lv1_device_dma_entries

A read-only capture, in lv1 on the reference console, of the entries of
the blocks of the address allocators that lv1 uses for the DMA regions
of devices 0, 1 and 2 of bus 1. The capture shows where lv1 placed each
region of the kernel's boot in its block, and that no other entry is in
a block.

`cellgov_ps3_abi::lv1::device_bus` gives lv1's path with each address.
The test `dma_entries_console_tests` holds the path's facts to this
capture and to `lv1_device_dma_segments`.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words that the reads
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-15, `cellgov ps3 peek --space lv1 --width 8` read the words
  below through webMAN's `peek.lv1` command, after the console had
  booted to the XMB. Each read took the address that the read before it
  gave. It read each page twice, and the two reads of every word agree.
  It wrote nothing to lv1 or lv2, used no poke, sent no hypercall and
  installed nothing on the console.
- Every address is lv1 heap or lv1 data. No address is MMIO. No row of
  `tests/micro/console_crashes.tsv` covers these addresses.
- The capture read the walk one step at a time. Then it read the same
  addresses again in the commands below. The two reads agree. Only the
  second reads are committed.
- The walk gave the same system bus object, allocators and blocks as
  the capture `lv1_device_dma_segments`.
- No console-identifying value is in this directory.

## lv1's path

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives the path. S is the system bus object.

- The partition's allocator of a device is the doubleword at
  S + 328 + 8 x k, with k = 2, 8 and 9 for devices 0, 1 and 2.
- An allocator holds its block list at +24 and the word that scales a
  new block at +48.
- A block holds the next block at +32 and its entry list at +64.
- A 64-byte entry holds the key at +8, its offset in the block at +16
  and +40, the next entry at +32, its size at +48 and its block at +56.

## The values

| Read | Value |
|---|---|
| S | 0x61D710 |
| allocators of k = 2, 8 and 9 | 0x61EAC0, 0x61EB80, 0x61EBC0 |
| allocator + 24 | 0x38B2D0, 0x1DFBE0, 0x5336C0 |
| allocator + 48 | 0, 0x80, 0x80 |

The entries, in list order:

| Device | Block | Entry | Key | Offset | Size |
|---|---|---|---|---|---|
| 0 | 0x38B2D0 | 0x38B340 | 2 | 0 | 0x10_0000 |
| 1 | 0x1DFBE0 | 0x1DFC50 | 2 | 0 | 0x4_0000 |
| 1 | 0x1DFBE0 | 0x1DFD00 | 2 | 0x8_0000 | 0x8_0000 |
| 1 | 0x1DFBE0 | 0x1DFDB0 | 2 | 0x80_0000 | 0x80_0000 |
| 1 | 0x530EA0 | 0x530F10 | 2 | 0 | 0x80_0000 |
| 1 | 0x531790 | 0x531800 | 2 | 0 | 0x1_0000 |
| 2 | 0x5336C0 | 0x533730 | 2 | 0 | 0x4_0000 |
| 2 | 0x5336C0 | 0x5337E0 | 2 | 0x8_0000 | 0x8_0000 |
| 2 | 0x5336C0 | 0x533890 | 2 | 0x80_0000 | 0x80_0000 |
| 2 | 0x53C970 | 0x53C9E0 | 2 | 0 | 0x80_0000 |
| 2 | 0x53D260 | 0x53D2D0 | 2 | 0 | 0x1_0000 |

- Each entry is a region of `GAME_OS_DMA_REGIONS`, at its offset and
  with its size, and each region of that table is an entry. So no entry
  of lv1 is in a block.
- The entries of each block are in offset order, and the head entry of
  each block is at offset 0.
- Each block's size in `lv1_device_dma_segments` is the size that its
  head region gives: for devices 1 and 2, 128 times the larger of the
  region's size and its page size, at most one 256 MB segment.

## Files

| File | Rows | Holds |
|---|---|---|
| `globals.tsv` | 1 | the system bus global |
| `allocators.tsv` | 3 | S + 328 + 8 x k for k = 2, 8 and 9 |
| `allocator_fields.tsv` | 6 | +24 and +48 of each allocator |
| `block_links.tsv` | 14 | +32 and +64 of each of the seven blocks |
| `entries.tsv` | 88 | +0 to +56 of each of the eleven entries |

Each file is the output of one `cellgov ps3 peek --out` command:

```text
cellgov ps3 peek --space lv1 --width 8 --address 0x3682C0 --out globals.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x61D868,0x61D898,0x61D8A0 --out allocators.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x61EAD8,0x61EAF0,0x61EB98,0x61EBB0,0x61EBD8,0x61EBF0 --out allocator_fields.tsv
cellgov ps3 peek --space lv1 --width 8 --address <each block + 32 and + 64> --out block_links.tsv
cellgov ps3 peek --space lv1 --width 8 --address <each entry + 0 to + 56> --out entries.tsv
```

`block_links.tsv` reads the seven blocks in the order of the table
above, and `entries.tsv` reads the entries in the order of the table
above, each in steps of 8.
