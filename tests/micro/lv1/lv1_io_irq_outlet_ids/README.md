# lv1_io_irq_outlet_ids

A read-only capture, in lv1 on the reference console, of the irq outlet
that lv1 binds to each device interrupt. It gives the outlet id that
lv1's `construct_io_irq_outlet` (hypercall 120) gave each of the 4.93
kernel's calls at [OFW-4.93 lv2_kernel a:0x8000000000096438].

CellGov's hypervisor answers those calls with these ids through
`GAME_OS_IO_IRQ_OUTLETS` in `cellgov_ps3_abi::lv1::io_irq_outlet`. The
tests `io_irq_outlet_console_tests` in `cellgov_ps3_abi` and
`cellgov_lv1` hold the rows to this capture.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words the reads
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A,
  a retail (CEX) unit, on 4.93 with custom firmware (EvilNAT 4.93 PEX,
  Cobra 8.5) and webMAN MOD 1.47.48.
- On 2026-11-25, `cellgov ps3 peek --space lv1 --width 8` read the
  doublewords below through webMAN's `peek.lv1` command, after the
  console had booted to the XMB. Each read took the address that the
  read before it gave. It read each page twice, and the two reads of
  every word agree. It wrote nothing to lv1 or lv2, used no poke, sent
  no hypercall and installed nothing on the console.
- Every address is lv1 heap or lv1 data. No address is MMIO. No row of
  `tests/micro/console_crashes.tsv` covers these addresses: each row is
  an lv2 range.
- Only the 165 words below are committed.
- No console-identifying value is in this directory.

## Where lv1 keeps the outlet

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives these steps. T is the io irq table.

- The handler loads T from the doubleword at 0x3740E0, which the TOC
  slot at r2 - 10528 locates [OFW-4.93 lv1 a:0x2C06AC-0x2C06B8]
  [OFW-4.93 lv1 a:0x357718-0x35771C].
- It refuses an interrupt id above 63
  [OFW-4.93 lv1 a:0x2C06B0-0x2C06C0].
- The outlet constructor [OFW-4.93 lv1 a:0x2DF6B8] calls the object
  constructor [OFW-4.93 lv1 a:0x2DF6F0], stores its partition at +120
  [OFW-4.93 lv1 a:0x2DF71C] and clears +128, the connection
  [OFW-4.93 lv1 a:0x2DF734]. An object's id is at its +72
  [OFW-4.93 lv1 a:0x2CC6DC-0x2CC6EC].
- The bind [OFW-4.93 lv1 a:0x2C0394] fails when the entry at
  T + 40 + 24 * id holds an outlet whose word at +8, shifted right by 2,
  is not 0 [OFW-4.93 lv1 a:0x2C03F8-0x2C0424]. It also fails when the
  doubleword at T + 1560 + 8 * id is not 0
  [OFW-4.93 lv1 a:0x2C0428-0x2C0438]. The bind writes neither word.
- On success the link function stores the outlet at +16 of the entry at
  T + 24 + 24 * id [OFW-4.93 lv1 a:0x2BEDD4]. So T + 40 + 24 * id holds
  the outlet of a bound interrupt id.

## The partition's object table

The capture `lv1_storage_device_port_ids` gives the game OS partition
0x91390 and the slots of its object table: the slot of id n in segment
0 is the doubleword at 0x12DB80 + 8 * n.

## Files

| File | Rows | Holds |
|---|---|---|
| `table.tsv` | 1 | T, the doubleword at 0x3740E0 |
| `entries.tsv` | 64 | the outlet at T + 40 + 24 * id, ids 0 to 63 |
| `claims.tsv` | 64 | the doubleword at T + 1560 + 8 * id, ids 0 to 63 |
| `outlets.tsv` | 32 | the words at +0, +8, +48, +72, +120, +128, +136 and +144 of each outlet |
| `object_table.tsv` | 4 | the object table slots of ids 28 to 31 |

Each file is the output of one `cellgov ps3 peek --out` command:

```text
cellgov ps3 peek --space lv1 --width 8 --address 0x3740E0 --out table.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x60E1F8,0x60E210,0x60E228,0x60E240,0x60E258,0x60E270,0x60E288,0x60E2A0,0x60E2B8,0x60E2D0,0x60E2E8,0x60E300,0x60E318,0x60E330,0x60E348,0x60E360,0x60E378,0x60E390,0x60E3A8,0x60E3C0,0x60E3D8,0x60E3F0,0x60E408,0x60E420,0x60E438,0x60E450,0x60E468,0x60E480,0x60E498,0x60E4B0,0x60E4C8,0x60E4E0,0x60E4F8,0x60E510,0x60E528,0x60E540,0x60E558,0x60E570,0x60E588,0x60E5A0,0x60E5B8,0x60E5D0,0x60E5E8,0x60E600,0x60E618,0x60E630,0x60E648,0x60E660,0x60E678,0x60E690,0x60E6A8,0x60E6C0,0x60E6D8,0x60E6F0,0x60E708,0x60E720,0x60E738,0x60E750,0x60E768,0x60E780,0x60E798,0x60E7B0,0x60E7C8,0x60E7E0 --out entries.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x60E7E8,0x60E7F0,0x60E7F8,0x60E800,0x60E808,0x60E810,0x60E818,0x60E820,0x60E828,0x60E830,0x60E838,0x60E840,0x60E848,0x60E850,0x60E858,0x60E860,0x60E868,0x60E870,0x60E878,0x60E880,0x60E888,0x60E890,0x60E898,0x60E8A0,0x60E8A8,0x60E8B0,0x60E8B8,0x60E8C0,0x60E8C8,0x60E8D0,0x60E8D8,0x60E8E0,0x60E8E8,0x60E8F0,0x60E8F8,0x60E900,0x60E908,0x60E910,0x60E918,0x60E920,0x60E928,0x60E930,0x60E938,0x60E940,0x60E948,0x60E950,0x60E958,0x60E960,0x60E968,0x60E970,0x60E978,0x60E980,0x60E988,0x60E990,0x60E998,0x60E9A0,0x60E9A8,0x60E9B0,0x60E9B8,0x60E9C0,0x60E9C8,0x60E9D0,0x60E9D8,0x60E9E0 --out claims.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x53e190,0x53e198,0x53e1c0,0x53e1d8,0x53e208,0x53e210,0x53e218,0x53e220,0x53e3d0,0x53e3d8,0x53e400,0x53e418,0x53e448,0x53e450,0x53e458,0x53e460,0x53e610,0x53e618,0x53e640,0x53e658,0x53e688,0x53e690,0x53e698,0x53e6a0,0x53e850,0x53e858,0x53e880,0x53e898,0x53e8c8,0x53e8d0,0x53e8d8,0x53e8e0 --out outlets.tsv
cellgov ps3 peek --space lv1 --width 8 --address 0x12DC60,0x12DC68,0x12DC70,0x12DC78 --out object_table.tsv
```

## The bound outlets

- T is 0x60E1D0, in lv1's heap.
- Four entries hold an outlet: interrupt ids 10, 11, 16 and 47 hold
  0x53E190, 0x53E3D0, 0x53E610 and 0x53E850. The other 60 entries
  hold 0.
- Each outlet's +120 is 0x91390, the game OS partition. Each +72 holds
  its id: 28, 29, 30 and 31 for interrupt ids 10, 11, 16 and 47.
- The object table slots of ids 28 to 31 hold the same four outlets.
- Each outlet's word at +8 is 4, so the bind refuses a second call for
  each of these interrupt ids.
- Each outlet's +128 is not 0, so the outlet was connected to a plug
  after its construction.
- The doubleword at T + 1560 + 8 * id is not 0 for ids 5, 8, 12, 13,
  14, 29, 30, 41, 49 and 50, and 0 for the other ids. No read gives
  what writes it. None of these ids is a bound outlet's interrupt id.

## What the capture gives

- lv1 gives the lowest free id each time
  [OFW-4.93 lv1 a:0x2CA3DC-0x2CA42C]. The ids 28 to 31 follow each
  other in the order of the interrupt ids. So the game OS partition made
  the four calls in that order, and no object that the table still
  holds took an id between them.
- The read gives the outlets bound at the time of the read. An outlet
  that lv1 destroyed before the read is not in it.
