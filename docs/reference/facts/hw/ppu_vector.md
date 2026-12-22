# The PPE vector unit

The facts of the PPE vector unit that the vector arms of `cellgov_ppu`
rest on: the vector element loads. They come from the AltiVec PEM and
from captures of the reference console. The items that point here are
in the `exec::mem` module of `cellgov_ppu`. The facts of the unaligned
vector accesses are on [ppu.md](ppu.md), section
`The unaligned vector accesses`.
[../README.md](../README.md) gives the form of a page.

## The vector element loads

| Fact | Citation |
| --- | --- |
| `lvebx` loads the byte at EA into byte EA[60:63] of VRT. | [AltiVec-PEM p:6-14 s:6.2] |
| `lvehx` loads the halfword at EA & ~1 into its slot of VRT. | [AltiVec-PEM p:6-16 s:6.2] |
| `lvewx` loads the word at EA & ~3 into its slot of VRT. | [AltiVec-PEM p:6-17 s:6.2] |
| On the reference console, `lvebx`, `lvehx` and `lvewx` fill the other lanes from the aligned quadword at every offset. | `ppu_lve_lanes` |
