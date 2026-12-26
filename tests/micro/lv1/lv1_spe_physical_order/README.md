# lv1_spe_physical_order

A read-only capture of the words that give each physical SPU index of
lv1 its SPE of the chip, on the reference console at firmware 4.93. It
gives these values:
- the real address of the chip's MMIO and the SPE fault bitmaps, from
  lv1's boot parameters;
- the ring in which lv1 numbers the chip's SPEs;
- the chip's SPE of each physical SPU index from 0 to 5, as lv1 keeps
  it.

`cellgov_ps3_abi::lv1::spe::area` holds the parameters and lv1's rule.
Its tests hold the rule to the SPEs of this capture. No probe runs, so
this directory has no manifest and no runner frame.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-22, `cellgov ps3 peek --space lv1 --width 8` read the
  doublewords through webMAN's `peek.lv1` command, after the console had
  booted to the XMB. It read each page twice, and the two reads of each
  word agree.
- The capture wrote nothing to lv1 or lv2, used no poke, sent no
  hypercall and installed nothing on the console.
- Each address comes from the shipped image. The capture followed no
  pointer that the console returned.
- No row of `tests/micro/console_crashes.tsv` covers these addresses.

## Where the words are

The shipped 4.93 `lv1.self`, decrypted offline and read with
`cellgov dev disasm`, gives the addresses. The TOC base is 0x35A038.

- **The boot parameters.** The table is at the address in the TOC slot
  at r2 - 11416 [OFW-4.93 lv1 a:0x3573A0-0x3573A4]. An entry has 40
  bytes: a key of 32 bytes and a doubleword. The entries start at +16 of
  the table. The first slot of a key is the sum of its bytes modulo 128
  [OFW-4.93 lv1 a:0x2BACB4-0x2BAD18]. The three keys sum to these slots:
  - `sys.cellos.spu.configure`: slot 5, at 0x2CE8;
  - `be.0.bp_base`: slot 31, at 0x30F8;
  - `be.0.spu.faultbm`: slot 68, at 0x36C0.
- **The ring.** The TOC slot at r2 + 32 points to it
  [OFW-4.93 lv1 a:0x35A058-0x35A05C].
- **The chip's SPEs.** lv1 stores the chip's SPE of the indices 0 to 5
  in the array that the TOC slot at r2 - 5296 points to
  [OFW-4.93 lv1 a:0x2F8060-0x2F80C0].
- **The SPU manager.** It is the static object that the TOC slot at
  r2 - 5072 points to [OFW-4.93 lv1 a:0x3B00A4-0x3B00B8]. Its state words
  start at +136, and its SPU count is at +168
  [OFW-4.93 lv1 a:0x3AFFB4-0x3AFFD4].
- **The two counts.** The SPEs with an index and the SPEs that lv1 keeps
  for itself are at 0x374208 and 0x37420C
  [OFW-4.93 lv1 a:0x35A020-0x35A02C].

## Files

| File | Rows | Holds |
|---|---|---|
| `words.tsv` | 32 | for each doubleword: its address, its field name, its width, the number of reads, whether they agree, and its value |
| `code.tsv` | 3 | for each code range: its first and last byte, what it holds, the doublewords read, whether each word's two reads agree, and how it compares with the shipped image |

## The values

- `be.0.bp_base` is 0x20000000000.
- `be.0.spu.faultbm` is 0x000000F700000018. The low word marks SPEs 3
  and 4 of the chip. The one clear bit in the low byte of the high word
  is SPE 4.
- `sys.cellos.spu.configure` is 0xFFFFFFFF. For this value, lv1 uses the
  fault bitmaps unchanged [OFW-4.93 lv1 a:0x3B0604-0x3B0610].
- The indices 0 to 5 are SPEs 6, 7, 5, 1, 0 and 2 of the chip.
- The SPU manager holds 7 SPUs. The state word of index 6 is 2, and each
  other one is 1.

## What the capture does not settle

The fault bitmaps belong to one chip. Another console can have another
faulty SPE, and lv1 then gives its indices other SPEs.
