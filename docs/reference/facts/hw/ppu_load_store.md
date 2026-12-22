# The PPE scalar loads and stores

The facts of the PPE scalar loads and stores that the memory arms of
`cellgov_ppu` rest on: the string loads. They come from the PowerPC
books and from captures of the reference console. The items that point
here are in the `exec::mem` module of `cellgov_ppu`. The facts of `lq`
are on [ppu.md](ppu.md), section `lq`.
[../README.md](../README.md) gives the form of a page.

## `lswx`

| Fact | Citation |
| --- | --- |
| With a zero count, the contents of RT are undefined. | [PPC-Book1 p:48 s:3.3.6] |
| On the reference console, an `lswx` with a zero count loads one byte, as a count of 1 does. | `ppu_reference_vectors` |
| On the reference console, an `lswx` with a zero count at an unmapped EA ends the process. | `ppu_may_trap_lswx_n0_null` |
