# lv2_gpu_device_records

A read-only capture of the 4.93 kernel's records of its `gpu_device_map`
calls (hypercall 212) on the reference console. The kernel has two sets
of them: a table with a record for each GPU device, and the record of
its audio driver, which maps devices 1 and 2. A record holds the outputs
of lv1's answer.

CellGov's hypervisor answers the calls with these values in
`cellgov_lv1`'s `device_map_console_tests`.

No probe runs, so this directory has no manifest and no runner frame.
The files under `peek/cech20-cex-493/` hold the words the reads returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-23, two `cellgov ps3 peek --space lv2 --width 8` commands,
  one for each file, read the doublewords below through webMAN's
  `peek.lv2` command, at the XMB. Each read each page twice, and the two
  reads agree. They wrote nothing to lv1 or lv2, used no poke and
  installed nothing on the console.
- No console-identifying value is in this directory.

## Where the records are

The shipped 4.93 `lv2_kernel.self`, decrypted offline and read with
`cellgov dev disasm`, gives the addresses. The kernel's r2 is
0x800000000034fbb0 [OFW-4.93 lv2_kernel a:0x8000000000003000]. Both
records are in the zero-filled part of the kernel's data segment, whose
file image ends at 0x8000000000368f60.

The table of the GPU devices:

- The kernel's map function loads the address of the table from the TOC
  slot r2 - 14656 [OFW-4.93 lv2_kernel a:0x80000000000e9184]. The slot
  holds 0x80000000004079a0 [OFW-4.93 lv2_kernel a:0x800000000034c270].
- The table has 16 records of 32 bytes
  [OFW-4.93 lv2_kernel a:0x80000000000e9644-0x80000000000e965c]. The byte
  at +0 of a record is 1 while the device is mapped.
- On r3 = 0 the map function stores r4 at +16 and r5 at +8, and then
  counts the users of the device in the word at +24
  [OFW-4.93 lv2_kernel a:0x80000000000e91c4-0x80000000000e9240].

The record of the audio driver:

- The driver loads the address of the record from the TOC slot r2 - 9064
  [OFW-4.93 lv2_kernel a:0x8000000000119f40]. The slot holds
  0x800000000040ebf8 [OFW-4.93 lv2_kernel a:0x800000000034d848].
- The driver maps the regions of devices 1 and 2 in its own address
  space. It stores the two addresses there at +8 and +16, and the r5 of
  the two calls at +24 and +32. It stores the first doubleword of the
  region of device 1 at +64
  [OFW-4.93 lv2_kernel a:0x800000000011a124-0x800000000011a160].

## Files

| File | Rows | Holds |
|---|---|---|
| `devices.tsv` | 64 | the four doublewords of each of the 16 records |
| `audio.tsv` | 9 | the doublewords from +0 to +64 of the audio driver's record |

## The records

- At the XMB, device 8 is the only mapped device of the table. Its
  address is 0x300000055000 and its size is 0x1000. The size exponent of
  a region is in bits 42 and up, and the region counter value sits below
  it, shifted left by the exponent. See `cellgov_ps3_abi::lv1::memory`.
  The counter value of the region is 0x55.
- The regions of devices 1 and 2 have the sizes 0x1000 and 0x8000.
- The first doubleword of the region of device 1 is 0x1a.

## What the capture does not show

The records of devices 3 to 7 are zero, so no console capture confirms
CellGov's answers for them. Those answers rest on the read of lv1's
code: the `lv1.gpu.device_table` facts, and for device 4 also the facts
of `topic:lv1.gpu.device_checks`. No probe sends the calls,
because they map GPU register pages in the caller's process.
