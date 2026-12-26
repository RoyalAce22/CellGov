# lv2_device_id_kept

A read-only capture of one word of the 4.93 kernel's memory on the
reference console: the first 4 of the 16 device ID bytes that the kernel
keeps from its own request 0x19003 to lv1. The word is not 0, so lv1
answered that request with status 0.

The capture is a check of a rule that lv1's code gives. Before lv1's
dispatcher manager sends a request on, it asks an access check with the
request's authority id. An internal rule of lv1 permits the kernel's id
for request 0x19003 (`topic:lv1.uart.request_authority_ids` in the facts
tables), and the capture agrees. The capture `lv2_aim_device_type` shows
that some request 0x19003 got status 0, but not whose request it was. The
test `uart_device_id_reply_console_tests` holds the authority id and the
status of `cellgov_ps3_abi::lv1::uart::GAME_OS_IDENTITY_DISPATCHER_REQUESTS`
to this capture.

No probe runs, so this directory has no manifest and no runner frame.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-25, `cellgov ps3 peek --space lv2 --width 4` read one word
  through webMAN's `peek.lv2` command, at the XMB. It read the page
  twice, and the two reads agree. It wrote nothing to lv1 or lv2, used
  no poke, sent no hypercall and installed nothing on the console.
- The address comes from the image alone. The capture read no pointer.
- The word is in the zero-fill part of the kernel's data segment, and no
  row of `tests/micro/console_crashes.tsv` covers its page.
- The word does not identify the console. The capture read none of the
  other 12 bytes.

## Where the kernel keeps the device ID

The shipped 4.93 `lv2_kernel.self`, decrypted offline and read with
`cellgov dev disasm`, gives these facts:

- The kernel's r2 is 0x800000000034fbb0
  [OFW-4.93 lv2_kernel a:0x8000000000003000].
- The TOC slot r2 - 26824 holds 0x80000000003e2e30, the address of the
  device ID bytes
  [OFW-4.93 lv2_kernel a:0x80000000003492e8-0x80000000003492ec]. No other
  doubleword of the image holds an address in the 16 bytes.
- Three instructions load the slot:
  - the check for a device ID of 0, which only reads the bytes
    [OFW-4.93 lv2_kernel a:0x8000000000051608];
  - the setup of a cipher key, which gives the bytes to the key function
    as input [OFW-4.93 lv2_kernel a:0x80000000000526ac-0x80000000000526c8];
  - the kernel's start code, which sends request 0x19003 with the
    authority id 0x1050000003000001
    [OFW-4.93 lv2_kernel a:0x8000000000051f1c-0x8000000000051f34].
- The getter that the start code calls writes the bytes only for status 0
  [OFW-4.93 lv2_kernel a:0x800000000022aec0-0x800000000022af4c].
- For another status, the start code writes 0 in each of the 16 bytes and
  goes on [OFW-4.93 lv2_kernel a:0x8000000000051f38-0x8000000000051f3c]
  [OFW-4.93 lv2_kernel a:0x8000000000052000-0x8000000000052044].

## What the capture shows

The word is 1. So the request 0x19003 of the kernel's start code, with
the authority id 0x1050000003000001, got status 0.

It does not show these things:

- the status of a request with another authority id;
- the status of the kernel's request 0x19004, which has another access
  class;
- whether the custom firmware wrote the bytes or patches the code. No
  capture read the running code.

## Files

| File | Rows | Holds |
|---|---|---|
| `device_id_word.tsv` | 1 | the address of the word, the number of reads, whether they agree, and the word |
