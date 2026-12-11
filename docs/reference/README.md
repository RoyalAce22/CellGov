# Reference tables

The generated and evidence tables. Most readers can skip them: they are
the record that a recompiler author or fuzz work checks a claim against.
A drift test keeps each one equal to the command that writes it, so
regenerate a table with its command and never edit it by hand.

## ppu/

[ppu/census.json](ppu/census.json) counts the words of each PPU
instruction in the PPU code of the installed titles, unit by unit: the
words CellGov runs, the words it refuses, and the words its decoder
does not recognize. `cellgov dev ppu-census --format json` prints the
record; the operator commits it here.

[ppu/coverage.md](ppu/coverage.md) lists each unit of the PPU reference
set with the evidence CellGov holds for it: whether it runs, which fuzz
descriptor covers it, its reference file, its console probe cases and
its words in the census. It shows a recompiler author which
instructions CellGov can answer for, and shows fuzz work where the
evidence is thin. `cellgov dev ppu-coverage-gen` writes it from the
census and the tracked evidence.

## spu/

[spu/sequence_relations.md](spu/sequence_relations.md) lists each SPU
sequence relation that CellGov checks: an instruction sequence and the
partner, another sequence or a fused form, that must leave the same
observed state. [spu/sequence_relations.json](spu/sequence_relations.json)
holds the same rows for a program to read. A recompiler author reads
them to see which fused forms CellGov can judge, and
`cellgov dev relations-check` checks a fused form's results against
them. `cellgov dev relations-gen` writes both files.
