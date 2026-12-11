# CellGov documentation

Read the [concepts](concepts/README.md) first, then the
[architecture](architecture/README.md), then the
[CLI reference](cli/README.md).

## Map

One row for each entry of this directory.

| Entry | What it holds | Who reads it |
| --- | --- | --- |
| [concepts/](concepts/README.md) | The shared vocabulary: observations, checkpoints, the null backend, cross-runner agreement, and the glossary. | Every reader, first. |
| [architecture/](architecture/README.md) | The invariants that span crates, the reason each design holds, and the facts too long for a code comment. | Contributors. |
| [guides/](guides/) | Hand-written how-tos for operators and users. | Operators. |
| [cli/](cli/README.md) | The generated command reference: one page for each command group, and the shared pages on exit codes, options, streams, the environment and JSON output. | Users of the `cellgov` command. |
| [reference/](reference/) | Generated and evidence tables. | Recompiler authors and fuzz work. |
| [titles.md](titles.md) | The generated compatibility matrix: which titles boot, to which checkpoint, and whether the runners agree there. | Anyone who asks what CellGov runs today. |
| [titles/](titles/) | The generated page of each title in the matrix. | Readers of the matrix. |
| [firmware.md](firmware.md) | The generated system-software matrix, firmware by firmware. | Anyone who asks which firmware CellGov runs. |
| [lv1/](lv1/README.md) | The generated LV1 archive: the hypercalls each kernel makes, the repository nodes it reads, and the answer of CellGov's hypervisor to each. | Hypervisor work. |
| [lv2/](lv2/README.md) | The generated LV2 archive: the retail firmware line, the routing of each syscall slot and the fidelity of each arm. | LV2 and kernel work. |
| [ppu_census.json](ppu_census.json) | The count of words of each PPU instruction in the installed titles. | Fuzz work. |
| [ppu_coverage.md](ppu_coverage.md) | The generated evidence CellGov holds for each unit of the PPU reference set. | Recompiler authors and fuzz work. |
| [bibliography.md](bibliography.md) | The manual or paper, and its edition, that each citation key names. | Anyone who resolves a citation. |
| [artwork/](artwork/) | The project banner. | The root README, which shows it. |

## Which layer owns a fact

A fact has one home. Look for it in this order:

1. **Code** is the ground truth. When code and prose disagree, the
   code wins.
2. **Code comments** are the quick reference: what an item does, why
   it does it, and its citation.
3. **The architecture documents** hold the rest: the invariants that
   span crates, the reason a design holds, and the facts too long for
   a comment. They do not restate the code.
