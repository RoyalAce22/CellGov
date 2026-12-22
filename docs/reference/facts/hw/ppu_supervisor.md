# The PPE supervisor forms

The facts of the PPE supervisor forms that the `supervisor` module of
`cellgov_ppu` rests on: the moves of a reserved SPR and the trace after
an MSR move. They come from the CBEA and the Cell Broadband Engine
Programming Handbook. The SPR privilege classes, with the handbook row
for a reserved SPR, are on [ppu.md](ppu.md), section `PPU_SPR_MAP`.
[../README.md](../README.md) gives the form of a page.

## `reserved_spr_move`

| Fact | Citation |
| --- | --- |
| E.4: in privileged state an mtspr or mfspr of an inaccessible SPR runs as a no-op. | [CBEA p:312 s:Appendix E] |

## `move_to_msr`

| Fact | Citation |
| --- | --- |
| The PPE decides the trace after an mtmsrd from MSR\[SE\] after the move, the opposite of the architecture. | [CBE-Handbook p:257 s:9.5.14] |
