# lv2_eeprom_flag_kept

A read-only capture of one byte of the 4.93 kernel's memory on the
reference console. The byte is a flag that the kernel sets only after
lv1's update manager answers its request 0x600B for the EEPROM byte
0x48C0A with status 0. The flag is set, so that status was 0.

lv1's code alone does not settle the status. The handler of the request
gives the status of its EEPROM read. Before that, lv1's dispatcher
manager asks an access check about the request, and a "no" gives a reply
of a status alone (`topic:lv1.uart.kernel_s_eeprom_request` in the facts
tables). An internal rule of lv1 permits the kernel's id for this request
(`topic:lv1.uart.request_authority_ids`). The test `uart_eeprom_reply_console_tests` holds the
status of `cellgov_ps3_abi::lv1::uart::GAME_OS_EEPROM_DISPATCHER_REQUESTS`
to this capture.

No probe runs, so this directory has no manifest and no runner frame.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-24, `cellgov ps3 peek --space lv2 --width 1` read one
  byte through webMAN's `peek.lv2` command, at the XMB. It read the page
  twice, and the two reads agree. It wrote nothing to lv1 or lv2, used
  no poke, sent no hypercall and installed nothing on the console.
- The address comes from the image alone. The capture read no pointer.
- The byte is in the zero-fill part of the kernel's data segment, and no
  row of `tests/micro/console_crashes.tsv` covers its page.
- No console-identifying value is in this directory.

## Where the kernel keeps the flag

The shipped 4.93 `lv2_kernel.self`, decrypted offline and read with
`cellgov dev disasm`, gives these facts:

- The kernel's r2 is 0x800000000034fbb0
  [OFW-4.93 lv2_kernel a:0x8000000000003000].
- The getter takes its object from the TOC slot r2 - 26880
  [OFW-4.93 lv2_kernel a:0x8000000000050758-0x8000000000050760]. The slot
  holds 0x80000000003e2210
  [OFW-4.93 lv2_kernel a:0x80000000003492b0-0x80000000003492b4]. No
  instruction stores to the slot through r2, and no other doubleword of
  the image points into the object.
- The flag is the byte at +2152 of the object, 0x80000000003e2a78. When
  it is set, the getter sends no request
  [OFW-4.93 lv2_kernel a:0x800000000004fa44-0x800000000004fa78].
- Three instructions store to the flag:
  - the constructor clears it [OFW-4.93 lv2_kernel a:0x8000000000050678],
    from one call in the kernel's start code
    [OFW-4.93 lv2_kernel a:0x8000000000265964];
  - the getter sets it to 1 when the byte is 0xFF
    [OFW-4.93 lv2_kernel a:0x800000000004fb10-0x800000000004fb44];
  - the getter sets it to 1 at the end of its path for another byte
    [OFW-4.93 lv2_kernel a:0x800000000004fcb0].
- Both setting paths start after the test of the request's status. A
  status other than 0 leaves the getter before them
  [OFW-4.93 lv2_kernel a:0x800000000004fafc-0x800000000004fb0c].

## What the capture shows

The flag is 1. So at least one request 0x600B of this boot for the byte
0x48C0A got status 0.

It does not show these things:

- the EEPROM byte: both paths set the flag;
- which of the getter's callers sent the request that got status 0;
- whether the custom firmware patches the getter, or the access rule of
  the kernel's id in lv1. I did not read the running code. In the capture
  `lv2_ss_eeprom_flags`, a homebrew process sent the request id 0x600B for
  another offset, 0x48C42, and got an error. So the same custom firmware
  does not permit the request id for each caller and offset.

## Files

| File | Rows | Holds |
|---|---|---|
| `kept_flag.tsv` | 1 | the address of the flag, the number of reads, whether they agree, and the byte |
