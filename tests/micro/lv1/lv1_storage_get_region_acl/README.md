# lv1_storage_get_region_acl

A read-only capture, in lv1 on the reference console, of the access
entries of each region of the storage devices. Those entries are what
`storage_get_region_acl` (hypercall 253) returns. The capture gives the
eight access entries of each region object that the region lists of
devices 1, 3 and 4 hold.

CellGov's hypervisor answers the call through
`cellgov_ps3_abi::lv1::storage_region_acl`. The test
`storage_region_acl_console_tests` holds the model's access lists to
this capture.

No probe runs, so this directory has no manifest and no runner frame.
The two files under `peek/cech20-cex-493/` hold the words that the
reads returned: `acl.tsv` as `cellgov ps3 peek` wrote it, and
`empty_list.tsv` as `runner_ps3 peek` wrote it.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48. `cellgov ps3 status` passed the profile before
  the reads.
- On 2026-12-12, `cellgov ps3 peek --space lv1 --width 8` read the words
  below through webMAN's `peek.lv1` command, with the console booted.
  It read each page twice, and the two reads of every word agree. It
  wrote nothing to lv1 or lv2, used no poke, sent no hypercall, changed
  no region or access entry and installed nothing on the console.
- The region objects are the ones that the region lists of
  `lv1_storage_create_region` give: 4 objects of device 1, 4 of device 3
  and 7 of device 4.
- Every address is lv1 heap or lv1 data, on the pages that
  `lv1_storage_create_region` read, below the recorded end of lv1 RAM.
  No address is MMIO. No row of `tests/micro/console_crashes.tsv` covers
  these addresses.

- On 2026-12-16, `runner_ps3 peek --space lv1 --width 8 --reads 2` read
  lv1 addresses 0x8 and 0x18 the same way, with the console booted. Both
  reads of each word agree. The two addresses are lv1 RAM below the
  recorded end, and no row of `tests/micro/console_crashes.tsv` covers
  them.

## The reads

- `acl.tsv`: for each of the 15 region objects, the 24 doublewords from
  +88 to +272. Each access entry is 24 bytes: the `ss.laid` value at +0,
  the rights at +8, and the used byte as the first byte of the
  doubleword at +16.
- `empty_list.tsv`: the doublewords at lv1 addresses 0x8 and 0x18. The
  manager's function loads them for a device with an empty region list:
  the link at +8 and the region object at +24 of a head of 0.

## What the capture shows

- lv1 holds 0 at addresses 0x8 and 0x18. So for a device with an empty
  region list, the manager's function returns -6 for each region id up
  to 7.

- 92 of the 120 entries are used.
- Each region names the `ss.laid` value 0x1070000001000001 in entry 0
  or 1. It holds the rights 3, except on the region of device 3 at
  sector 8, where it holds 0xB.
- These regions also name the game OS partition's `ss.laid` value
  0x1070000002000001 with the rights 3: regions 2 and 3 of device 1,
  regions 1 to 3 of device 3, and regions 2 to 5 of device 4.
- Region 2 of device 3 and region 2 of device 4 also name
  0x1020000003000001, with the rights 3 and 1. Region 5 of device 4
  also names 0x1080000004000001 with the rights 3.
- Region 0 of each device and region 1 of device 1 use entry 0 only.
  Every other region marks each of its remaining entries used, with an
  `ss.laid` value of 0 and rights of 0.
- The region id is the index in lv1's list. On device 3, region 1 is
  the region at sector 8, which the game OS partition's repository nodes
  do not give.
