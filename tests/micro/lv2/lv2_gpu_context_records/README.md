# lv2_gpu_context_records

A read-only capture of the 4.93 kernel's four GPU context records on the
reference console. A record holds the two inputs of the kernel's
`gpu_context_allocate` call (hypercall 217) and r4 to r8 of lv1's answer.

CellGov's hypervisor answers the call with these values in
`cellgov_lv1`'s `context_console_tests`.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the words the read returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-22, one `cellgov ps3 peek --space lv2 --width 8` command
  read the doublewords below through webMAN's `peek.lv2` command, at the
  XMB. It read each page twice, and the two reads agree. It wrote nothing
  to lv1 or lv2, used no poke and installed nothing on the console.
- No console-identifying value is in this directory.

## Where the records are

The shipped 4.93 `lv2_kernel.self`, decrypted offline and read with
`cellgov dev disasm`, gives the addresses. The kernel's r2 is
0x800000000034fbb0 [OFW-4.93 lv2_kernel a:0x8000000000003000].

- The kernel's context function loads the address of the table from the
  TOC slot r2 - 14424 [OFW-4.93 lv2_kernel a:0x80000000000ebd68]. The slot
  holds 0x800000000040a370 [OFW-4.93 lv2_kernel a:0x800000000034c358]. The
  address is in the zero-filled part of the kernel's data segment, whose
  file image ends at 0x8000000000368f60.
- The table has 4 records of 1168 bytes
  [OFW-4.93 lv2_kernel a:0x80000000000ebda0-0x80000000000ebdbc]. The
  function takes the first record whose word at +0 is 0, clears the
  record and stores 1 at +0
  [OFW-4.93 lv2_kernel a:0x80000000000ebe00-0x80000000000ebe28].
- It stores the memory handle at +8 and the system mode at +16, and sends
  hypercall 217 with them in r3 and r4
  [OFW-4.93 lv2_kernel a:0x80000000000ebe2c-0x80000000000ebe48].
- On r3 = 0 it stores r4 as the word at +4, and r5 to r8 as the
  doublewords at +24, +40, +56 and +72
  [OFW-4.93 lv2_kernel a:0x80000000000ebe4c-0x80000000000ebe64].
- The kernel's free function clears the words at +0 and +8 of a record,
  and leaves the outputs
  [OFW-4.93 lv2_kernel a:0x80000000000eb8b0-0x80000000000eb8b8].

## Files

| File | Rows | Holds |
|---|---|---|
| `contexts.tsv` | 28 | the doublewords at +0, +8, +16, +24, +40, +56 and +72 of each of the 4 records |

## The records

| Record | Used | Handle | Memory | Mode | r5 | r6 | r7 | r8 |
|---|---|---|---|---|---|---|---|---|
| 0 | 1 | 0x55555555 | 0x5a5a5a5a | 0x820 | 0x4400001c0000 | 0x4000000c0000 | 0x480000340000 | 0x10000 |
| 1 | 0 | 0x55555554 | 0 | 0x200 | 0x4400001c1000 | 0x4000000c4000 | 0x480000350000 | 0x10000 |
| 2, 3 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

- Record 0 is a live context, at the XMB. Record 1 is a freed context.
- r6, r7 and r5 of record 0 are the start addresses of three regions of
  the GPU open. Their region counter values are 12, 13 and 14. The size
  exponent is in bits 42 and up, and the counter value sits below it,
  shifted left by the exponent. See `cellgov_ps3_abi::lv1::memory`.
- Record 1 has the next unit of each: 0x1000, 0x4000 and 0x10000 bytes
  after record 0.
