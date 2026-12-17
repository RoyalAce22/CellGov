# lv1_storage_delete_region

A read-only capture, in lv1 on the reference console, of the storage
bus object's protection word. That word decides whether
`storage_delete_region` (hypercall 251) refuses to delete a region
whose access entry 0 holds the right 0x8.

CellGov's hypervisor answers the call through
`cellgov_ps3_abi::lv1::storage_region_delete`. The test
`storage_region_delete_console_tests` holds the model's word to this
capture.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the words that the reads
returned, as `cellgov ps3 peek` wrote them.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-12, `cellgov ps3 peek --space lv1 --width 8` read the words
  below through webMAN's `peek.lv1` command, with the console booted.
  It read each page twice, and the two reads of every word agree. It
  wrote nothing to lv1 or lv2, used no poke, sent no hypercall, deleted
  or changed no region and installed nothing on the console.
- The device objects and the storage bus object are the ones that
  `lv1_storage_create_region` gives. Every address is on a page that
  `lv1_storage_create_region` read, below the recorded end of lv1 RAM.
  No address is MMIO. No row of `tests/micro/console_crashes.tsv` covers
  these addresses.

## The reads

`bus.tsv`:
- the bus object pointer at +128 of devices 1, 3 and 4;
- the protection word at +3976 of the storage bus object.

## What the capture shows

- The bus object pointer of devices 1, 3 and 4 is the storage bus
  object.
- The protection word is 1. So lv1 refuses to delete region 1 of
  device 3, the region at sector 8, whose entry 0 holds the rights 0xB.
  No other region's entry 0 holds the right 0x8.
