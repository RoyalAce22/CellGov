# Reference tables

The generated and evidence tables. The title and firmware matrices say
what CellGov runs today. The other tables are the record that a
recompiler author or fuzz work checks a claim against, and most readers
can skip them. A drift test keeps each generated table equal to the
command that writes it, so regenerate a table with its command and
never edit it by hand.

The LV1, LV2 and facts archives are text tables in one format. The
`cellgov_archive` crate holds that format and the firmware and PUP
tables that more than one archive refers to.

## titles/

[titles/README.md](titles/README.md) is the compatibility matrix: one
row for each game title at its reference cell, with the checkpoint it
reaches and whether the two runners agree there. Each title has its own
page beside it, a grid of every cell its manifest declares. Anyone who
asks what CellGov runs today reads it. `cellgov dev titles-gen` writes
the matrix and the title pages from `title_manifests/` and the committed
fixtures.

## firmware.md

[firmware.md](firmware.md) is the same matrix for the software that
ships inside every firmware image, one row for each firmware version.
`cellgov dev titles-gen` writes it in the same run.

## lv1/

[lv1/](lv1/README.md) is the LV1 archive: the lv1 hypercalls each LV2
kernel makes and the repository nodes it reads, with the answer of
CellGov's hypervisor to each. Hypervisor work reads it. The
`cellgov_lv1_archive` drift tests write it and keep it true.

## lv2/

[lv2/](lv2/README.md) is the LV2 archive: the retail firmware line, the
syscall census of each acquired firmware, the routing of each syscall
slot and the fidelity of each arm. LV2 and kernel work reads it. The
`cellgov_lv2_archive` drift test writes it and keeps it true; a few of
its tables are curated by hand, and its README says which.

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

## facts/

[facts/](facts/README.md) holds the facts that CellGov reads from the
firmware and the hardware documents, one fact to a table row with its
citations and tags. The `Facts:` line of an item's doc comment names
the tags or fact ids of the reads behind it. `cellgov dev ref facts`
adds, edits and withdraws the rows; the `cellgov_facts_archive` tests
check each row and keep the rendered SQL true.

## boot_log.md

[boot_log.md](boot_log.md) is the format of `CellGov.log` and `debug.log`,
the logs that CellGov keeps of each boot: the head, the columns, the five levels and what may
not be in a line. It is written by hand. Anyone who reads a log, or writes a script
for one, reads it.
