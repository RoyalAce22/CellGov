# lv1_storage_create_region

A read-only capture, in lv1 on the reference console, of the lv1 state
that decides the checks of `storage_create_region` (hypercall 250) for
the game OS partition. The capture gives these parts of that state:

- the policy entry 4 that lv1 asks for the call;
- the method table of each storage device, and the byte of device 3
  that its slot 42 tests;
- the region manager of each storage device and of the storage bus:
  its region list and its count of free region objects;
- the block size of devices 1, 3 and 4 and of the storage bus.

CellGov's hypervisor answers the call through
`cellgov_ps3_abi::lv1::storage_region`. The test
`storage_region_console_tests` holds the model's state to this capture.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words that the reads
returned, as `cellgov ps3 peek` wrote them.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-12, `cellgov ps3 peek --space lv1` read the words below
  through webMAN's `peek.lv1` command, with the console booted. Each
  read took the addresses that the reads before it gave. It read each
  page twice, and the two reads of every word agree. It wrote nothing to
  lv1 or lv2, used no poke, sent no hypercall, created no region and
  installed nothing on the console.
- Every address is lv1 heap or lv1 data, below the recorded end of lv1
  RAM. No address is MMIO. No row of `tests/micro/console_crashes.tsv`
  covers these addresses.
- The byte that slot 42 of device 3 tests was read with `--width 1`.
  Every other word was read with `--width 8`.
- The `ss.laid` value of the game OS partition comes from
  `tests/micro/lv1/lv1_storage_controller_query`. It is the authority id
  of the game OS partition, which is the same on each console. No
  console-identifying value is in this directory.

## The reads

1. `pointer.tsv`: the policy TOC slot 0x35A0B0 and the global G that it
   holds. `bus.tsv`: the storage bus global 0x368388.
2. `table.tsv`: the policy table T at +0 and the entry pointer of
   index 4 at T + 48. `bus.tsv`: the bus object's region manager pointer
   at +144, and the device object pointers at +3816 + 8 x id for ids 0
   to 6.
3. `entry.tsv`: the byte count at +8 of entry 4. `object.tsv`: the
   method table at +0 and the region manager pointer at +144 of each
   device object. `byte.tsv`: the byte at +7904 of device 3.
4. `records.tsv`: the two 32-byte records of entry 4, from +16.
   `manager.tsv`: for the bus and devices 1, 3 and 4, the manager's
   device pointer at +8, its free list at +2264 (head, tail and count)
   and its region list at +2288 (head, tail and count).
5. `region.tsv`: the walk of each region list. For each region object
   the read took the next link at +8, the owner at +24, the word at +56,
   the start sector at +64 and the sector count at +72.
6. `object.tsv`: the block size at +3464 of devices 1, 3 and 4 and of
   the storage bus object.

## What the capture shows

- Entry 4 holds two records. The first matches the game OS partition's
  `ss.laid` value under a full mask, names command 1 and holds the
  right 1. So the policy passes the call of the game OS partition.
- The method tables are the ones that the device open capture reads.
  Slot 42 answers false for devices 0 and 2, and true for devices 1 and
  4. For device 3 the tested byte is 0, so slot 42 answers true.
- Device 1 lists 4 regions and holds 4 free region objects. Device 3
  lists 4 regions and holds 4 free objects. Device 4 lists 7 regions and
  holds 1 free object. Devices 1 and 4 list the regions that the game OS
  partition's repository nodes give. Device 3 also lists a region of
  0x80000 sectors at sector 8, which those nodes do not give.
- The storage bus object's manager holds no region, and the bus
  object's block size is 0.
