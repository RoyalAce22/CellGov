# lv2_logical_spe_type_0_objects

A read-only capture of the 4.93 kernel's type 0 logical SPE objects on
the reference console. The kernel makes them at boot, one for each SPU
that the repository node `bi.spun` counts. For each SPE, the capture
gives the values that lv1's `construct_logical_spe` (hypercall 57)
returned to the kernel's type 0 call:
- the spe id;
- the area and the second area;
- for the first SPE, the problem state and priv2 addresses;
- r7.

For each SPE it also gives the outlet id of each interrupt class that
lv1's `get_spe_irq_outlet` (hypercall 78) gave the kernel.

CellGov's hypervisor answers those calls with these values in
`cellgov_lv1`'s `construct_type_0_tests`, and `cellgov_ps3_abi`'s
`spe_type_0_console_tests` checks the table of ids against the file.

No probe runs, so this directory has no manifest and no runner frame.
The file under `peek/cech20-cex-493/` holds the words the read returned.

## Method

- The console is the reference profile `cech20-cex-493`: a CECH-2001A on
  retail 4.93 with custom firmware (EvilNAT 4.93 PEX, Cobra 8.5) and
  webMAN MOD 1.47.48.
- On 2026-12-15, `cellgov ps3 peek --space lv2 --width 8` read the
  doublewords below through webMAN's `peek.lv2` command, after the
  console had booted to the XMB. It read each page twice, and the two
  reads agree. It read the array slot and the counts twice more, in a
  later call, with the same values. A third call, the same day, read
  the outlet ids.

  It wrote nothing to lv1 or lv2, used no poke and installed nothing on
  the console.
- Only the words below are committed.
- No console-identifying value is in this directory.

## Where the objects are

The shipped 4.93 `lv2_kernel.self`, decrypted offline and read with
`cellgov dev disasm`, gives the addresses. The kernel's r2 is
0x800000000034fbb0 [OFW-4.93 lv2_kernel a:0x8000000000003000].

- The boot function at 0x8000000000038728 reads `bi.spun`
  [OFW-4.93 lv2_kernel a:0x8000000000038754] and `bi.spursvn`
  [OFW-4.93 lv2_kernel a:0x800000000003875c]. It loads the array's
  address from the TOC slot r2 - 28648
  [OFW-4.93 lv2_kernel a:0x8000000000038778], and gives the array
  `bi.spun` and `bi.spursvn` less `bi.spun`
  [OFW-4.93 lv2_kernel a:0x800000000003877c-0x8000000000038788]. The
  callee stores them as the words at +0 and +4
  [OFW-4.93 lv2_kernel a:0x80000000000386c8-0x80000000000386cc].
- The slot r2 - 28648 holds 0x80000000003de0c8
  [OFW-4.93 lv2_kernel a:0x8000000000348bc8]. The address is in the
  zero-filled part of the kernel's data segment: the segment's file
  image ends at 0x8000000000368f60. So each field below is 0 when the
  kernel starts.
- For each i below `bi.spun`, the function calls 0x800000000003568c on
  the object at the array + 24 + 1080 * i, with i in r4
  [OFW-4.93 lv2_kernel a:0x8000000000038794-0x80000000000387c8].
- 0x800000000003568c stores i as the word at +80
  [OFW-4.93 lv2_kernel a:0x80000000000356cc]. It sets r3 to r7 to 12,
  r8 to the vas id and r9 to 0
  [OFW-4.93 lv2_kernel a:0x80000000000356a8-0x80000000000356d4], and
  sends hypercall 57 [OFW-4.93 lv2_kernel a:0x80000000000356dc]. On
  r3 = 0 it stores r4 at +104, r5 at +96, r6 at +88, r7 at +112, r8 at
  +16 and r9 at +8
  [OFW-4.93 lv2_kernel a:0x80000000000356e0-0x80000000000356fc]. It then
  sends hypercall 207 with the spe id and i
  [OFW-4.93 lv2_kernel a:0x8000000000035700-0x8000000000035710].
- Later the function sends hypercall 78 with the spe id from +8 in r3
  and each class from 0 to 2 in r4. On r3 = 0 it stores r4 at +120,
  +128 or +136 for class 0, 1 or 2
  [OFW-4.93 lv2_kernel a:0x8000000000035770-0x800000000003579c].

## Files

| File | Rows | Holds |
|---|---|---|
| `type_0_objects.tsv` | 52 | for each word: its address, its field, its width in bytes, the number of reads, whether they agree, and its value |

The fields are these:
- `array`: the TOC slot.
- `counts`: the words at +0 and +4 of the array.
- For each SPE n from 0 to 5, these fields of its object:
  - `spe_n_id`: +8, from r9;
  - `spe_n_shadow`: +16, from r8;
  - `spe_n_index`: the word at +80, in the high half of the doubleword;
  - `spe_n_area`: +88, from r6;
  - `spe_n_r7`: +112, from r7;
  - `spe_n_outlet_0` to `spe_n_outlet_2`: +120, +128 and +136, from r4
    of hypercall 78.
- For SPE 0 also these fields:
  - `spe_0_problem`: +96, from r5;
  - `spe_0_priv2`: +104, from r4.

## The live objects

- The slot holds its stock value, so the object words are at the
  addresses that the image gives.
- The counts are 6 and 1: `bi.spun` is 6, and `bi.spursvn` is 7.
- Each SPE's index word is n, so the six objects are the loop's six
  calls in order. Each spe id is not 0, so each call returned r3 = 0.
- The spe ids are 32, 36, 40, 44, 48 and 52. lv1 gives a new object the
  first free id of the partition's object table. The type 0 worker makes
  the SPE and then its three irq outlets, so each call takes four ids;
  see `cellgov_ps3_abi::lv1::spe`.
- The outlet ids of each SPE are the three ids above its spe id, in
  class order. Each is not 0, so each hypercall 78 returned r3 = 0.
- The area of SPE n is the 512 KB region of the partition's region
  counter value 15 + 2n. Its second area is the 4 KB region of the next
  value, 16 + 2n. The size exponent is in bits 42 and up, and the
  counter value sits below it, shifted left by the exponent. See
  `cellgov_ps3_abi::lv1::memory`.
- SPE 0's problem state address is its area + 0x40000, and its priv2
  address is its area + 0x60000, as for a type 1 SPE.
- r7 is 0 for each SPE.
