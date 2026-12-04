# lv1_repository_mu

A read-only capture of v1 of lpar 1's `mu` / 1 / `size` repository
node in lv1, on the reference console at firmware 4.93. The value is
the end of lv1 RAM that `tests/micro/lv1_ram_bound.tsv` records. The
PS3 runner refuses an lv1 peek whose page is not wholly below that end.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the value the read
returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A,
  a retail (CEX) unit, on 4.93 with custom firmware (EvilNAT 4.93 PEX,
  Cobra 8.5) and webMAN MOD 1.47.48. It is not a debug or tool unit.
- The capture used one command,
  `cellgov ps3 peek --space lv1 --width 8 --address 0x689D78 --reads 1`,
  through the runner's console queue, after the console had booted to
  the XMB, on 2026-11-28. The command read webMAN's `peek.lv1` page
  0x689C00 to 0x689DFF once. It wrote nothing to lv1 or lv2, used no
  poke, sent no hypercall and installed nothing on the console.
- No end of lv1 RAM was recorded yet. The runner of that day admitted
  an lv1 page that a committed lv1 capture names, and it read the node
  address column of `lv1_repository_list` as naming this page. That
  walk read the page twice, with agreeing values. The runner now reads
  only `address` columns, so this capture is the one that names the
  page.
- The console's status page answered after the read.
- Only the node's key and v1 are committed. The raw page is deleted.
- No row of `tests/micro/console_crashes.tsv` covers this address.
- No console-identifying value is in this directory.

## The address, derived by hand

The address comes from committed files only. No value that this
capture read is used as an address.

1. `lv1_repository_list/peek/cech20-cex-493/list.tsv` holds the node of
   lpar 1 with the key words `mu` (0x000000006D750000), 1, `size`
   (0x73697A6500000000) and 0. The walk found the node at the address
   0x689D10, read it twice, and the reads agree.
2. The README of `lv1_repository_list` gives the node layout: v1 is at
   +104 (0x68), and v2 at +112.
3. 0x689D10 + 0x68 = 0x689D78. It is a multiple of 8.
4. The 0x200-byte peek page that holds it starts at 0x689C00. The walk
   of `lv1_repository_list` read the node's next pointer, key and key
   words at 0x689D40 to 0x689D6F, on the same page.

## The value

| Node | Address of v1 | Reads | v1 |
|---|---|---|---|
| `mu` / 1 / `size` | 0x689D78 | 1 | 0x10000000 |

0x10000000 is 256 MiB. `peek.lv1` reads real addresses, and the lv1
data that the committed captures read lies at low real addresses, from
the hypercall table to the repository nodes. So lv1 RAM is taken to
run from real address 0 to 0x10000000, and
`tests/micro/lv1_ram_bound.tsv` records 0x10000000 as its end.

The end is a multiple of the runner's 0x200-byte page, so no page
straddles it.

This capture does not trace the lv1 code that creates the node. Its
value is that of one CECH-2001A.

## Files

| File | Rows | Holds |
|---|---|---|
| `node.tsv` | 1 | the firmware, the key, the lv1 address of v1, the number of reads, whether they agree, and v1 |
