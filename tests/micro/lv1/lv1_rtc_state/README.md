# lv1_rtc_state

A read-only capture of two lv1 globals that lv1's `get_rtc` handler
(hypercall 232) reads before it asks the system controller for the
real-time clock, on the reference console at firmware 4.93. CellGov's
hypervisor reads this capture, through `cellgov_ps3_abi::lv1::rtc`, to
take the handler's path as the console does.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the doublewords the reads
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- webMAN's `peek.lv1` HTTP command returns 0x200 bytes of lv1 memory at
  an address. The capture used that command only, through
  `cellgov ps3 peek --space lv1 --width 8`, after the console had booted
  to the XMB. It wrote nothing to lv1 or lv2, used no poke and installed
  nothing on the console.
- Each page was read twice, on 2026-12-12. The two reads are identical.
- Only the two doublewords are committed. The rest of each page is lv1
  data that CellGov does not use.
- No console-identifying value is in this directory.

## Where the globals are

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives the addresses:

- The handler first calls a routine that reads the doubleword that the
  TOC slot [OFW-4.93 lv1 a:0x352180] locates, 0x35B448. The routine
  returns true only when the doubleword is 1
  [OFW-4.93 lv1 a:0x20A0E4-0x20A11C]. The image holds -1 there, and the
  routine's first call replaces it with the value of lv1's setting
  `sys.syscon.protocol_version` [OFW-4.93 lv1 a:0x31DF28], or with 0
  when the lookup fails [OFW-4.93 lv1 a:0x20A124-0x20A188]. When the
  routine returns false, the handler returns 0 in r3, r4 and r5
  [OFW-4.93 lv1 a:0x2F7648-0x2F765C].
- The handler's millisecond clock divides the time base by 100 times the
  doubleword at 0x372148 [OFW-4.93 lv1 a:0x2B9BB0-0x2B9C40]. Its first
  call sets that doubleword to lv1's setting `be.0.tb_clk` divided by
  100000.

## Files

| File | Rows | Holds |
|---|---|---|
| `state.tsv` | 2 | each global's address, the number of reads, whether they agree, and the doubleword |

## The values

- 0x35B448 holds 1, so the handler goes on to its millisecond test.
- 0x372148 holds 0x31E, 798: a time-base clock of 79,800,000 Hz, so the
  millisecond clock is the time base divided by 79,800.
