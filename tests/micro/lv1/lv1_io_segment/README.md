# lv1_io_segment

A read-only capture, in lv1 on the reference console, of lv1's I/O
address space 0: its count, its first segments, the segment object that
lv1 holds for segment 0, and the first eight entries of its segment
table, and the I/O page table of segment 0. The capture shows that the
4.93 kernel's one `allocate_io_segment` (hypercall 116) call got
segment 0, and that segments 1 to 7 are free. It also shows that the
kernel's `put_iopte` (hypercall 15) calls wrote an entry for each page
of segment 0.

`cellgov_ps3_abi::lv1::device_bus` gives lv1's path with each address.
The test `io_segment_console_tests` holds the path's facts to this
capture.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words that the reads
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-12, `cellgov ps3 peek --space lv1` read the words below
  through webMAN's `peek.lv1` command, after the console had booted to
  the XMB. Each read took the address that the read before it gave. It
  read each page twice, and the two reads of every word agree. It wrote
  nothing to lv1 or lv2, used no poke, sent no hypercall and installed
  nothing on the console.
- Every address is lv1 heap or lv1 data. No address is MMIO. No row of
  `tests/micro/console_crashes.tsv` covers these addresses.
- A field that lv1 reads as a 32-bit word was read with `--width 4`.
- No console-identifying value is in this directory. The owner word is
  the address of a partition object in lv1's heap.

## lv1's path

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives the path.

- The count of address spaces is the word at the address in the TOC
  slot r2 - 8480 (0x357F18). The table is the doubleword at the address
  in the TOC slot r2 - 8488 (0x357F10). Its entry 0 is address space 0,
  called A here.
- A + 64 is the segment allocator. Its chunk array is at +24. Chunk 0
  holds segments 0 to 63: its slot stride at +48, its bit words at +64
  and its slot base at +72. A set bit marks a free segment, with bit 0 of
  word 0 for segment 0.
- Slot n holds the object of segment n. The object holds the owner
  partition at +56 (0 for lv1's own segments), the segment at +64, the
  size at +72, the page shift word at +88 and the address of its I/O
  page table at +408.
- A + 392 is the segment table. Entry n holds the valid bit 63, the page
  table's address, the page table's size in 4 KB pages less 1 at bit 5,
  and the page shift's code in the low bits: 1 for 4 KB pages.

## The values

| Read | Address | Value | What it gives |
|---|---|---|---|
| TOC slot r2 - 8480 | 0x357F18 | 0x373D70 | the count's word |
| TOC slot r2 - 8488 | 0x357F10 | 0x373D78 | the table's global |
| the count | 0x373D70 | word 1 | one address space |
| the table | 0x373D78 | 0x609FE0 | the table |
| entry 0 | 0x609FE0 | 0x60FE10 | A |
| A + 64 + 24 | 0x60FE68 | 0x610340 | the chunk array |
| chunk 0 | 0x610340 | 0x61D480 | chunk 0 |
| chunk + 48, + 64, + 72 | 0x61D4B0 | 8, 0x61D4E0, 0x61D500 | the stride, the bit words and the slots |
| bit word 0 | 0x61D4E0 | 0xFFE3FFFBFFEBC0FE | segment 0 held, segments 1 to 7 free |
| slot 0 | 0x61D500 | 0x58D290 | the object of segment 0 |
| object + 56, + 64, + 72 | 0x58D2C8 | nonzero, 0, 0x20000 | a partition's segment 0 of 0x20000 bytes |
| object + 88 | 0x58D2E8 | word 12 | pages of 4 KB |
| object + 408 | 0x58D428 | 0x5A2000 | the I/O page table |
| A + 392 | 0x60FF98 | 0x611000 | the segment table |
| entries 0 to 7 | 0x611000 | 0x80000000005A2001, then 0 | segment 0 alone is valid |
| I/O page table entries 0 to 31 | 0x5A2000 | 0xE000000000820001 to 0xE00000000083F001 | each page of segment 0 holds the flags 0xE000000000000000, a real address and the I/O id 1 |

The kernel's audio driver allocates 0x20000 bytes with pages of 4 KB in
address space 0. Segment 0 has that size and that page shift, and a
partition owns it, so it is the kernel's segment. lv1's own calls give
the owner 0.

## Files

| File | Rows | Holds |
|---|---|---|
| `globals.tsv` | 2 | the two TOC slots |
| `count.tsv` | 1 | the count |
| `table.tsv` | 2 | the table's global and entry 0 |
| `chunk.tsv` | 5 | the chunk array, chunk 0 and its +48, +64 and +72 |
| `bitmap.tsv` | 1 | bit word 0 of chunk 0 |
| `slot.tsv` | 1 | slot 0 |
| `segment.tsv` | 4 | +56, +64, +72 and +408 of the object of segment 0 |
| `segment_shift.tsv` | 1 | +88 of the object of segment 0 |
| `iopt.tsv` | 32 | entries 0 to 31 of the I/O page table of segment 0 |
| `iost.tsv` | 9 | A + 392 and entries 0 to 7 of the segment table |

Each file is the output of one `cellgov ps3 peek --out` command:

```text
cellgov ps3 peek --space lv1 --width 8 --address 0x357F18,0x357F10 --out globals.tsv
cellgov ps3 peek --space lv1 --width 4 --address 0x373D70 --out count.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x373D78,0x609FE0 --out table.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x60FE68,0x610340,0x61D4B0,0x61D4C0,0x61D4C8 --out chunk.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x61D4E0 --out bitmap.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x61D500 --out slot.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x58D2C8,0x58D2D0,0x58D2D8,0x58D428 --out segment.tsv
cellgov ps3 peek --space lv1 --width 4 --address 0x58D2E8 --out segment_shift.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x60FF98,0x611000,0x611008,...,0x611038 --out iost.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x5A2000,0x5A2008,...,0x5A20F8 --out iopt.tsv
```

Each elided list reads each doubleword in steps of 8. The I/O page
table was read later on the same day. Reads of slot 0 and of +56, +72
and +408 of the segment object just before it gave the values above
again.
