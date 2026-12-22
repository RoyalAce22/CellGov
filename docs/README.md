# CellGov documentation

Read the [concepts](concepts/README.md) first, then the
[architecture](architecture/README.md), then the
[CLI reference](cli/README.md).

## Map

One row for each entry of this directory.

| Entry                                   | What it holds                                                                                                                                                                                           | Who reads it                                                               |
| --------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| [concepts/](concepts/README.md)         | The shared vocabulary: observations, checkpoints, the null backend, cross-runner agreement, and the glossary.                                                                                           | Every reader, first.                                                       |
| [architecture/](architecture/README.md) | The invariants that span crates, the reason each design holds, and the facts too long for a code comment.                                                                                               | Contributors.                                                              |
| [guides/](guides/)                      | Hand-written how-tos for operators and users.                                                                                                                                                           | Operators.                                                                 |
| [cli/](cli/README.md)                   | The generated command reference: one page for each command group, and the shared pages on exit codes, options, streams, the environment and JSON output.                                                | Users of the `cellgov` command.                                            |
| [reference/](reference/README.md)       | Generated and evidence tables: the title and firmware matrices, the LV1 and LV2 archives, the PPU census and coverage, the SPU sequence relations, and the fact rows of the firmware and the hardware.  | Anyone who asks what CellGov runs today; recompiler authors and fuzz work. |
| [bibliography.md](bibliography.md)      | The manual or paper, and its edition, that each citation key names.                                                                                                                                     | Anyone who resolves a citation.                                            |
| [artwork/](artwork/)                    | The project banner.                                                                                                                                                                                     | The root README, which shows it.                                           |

## Which layer owns a fact

A fact has one home. Look for it in this order:

1. **Code** is the ground truth. When code and prose disagree, the
   code wins.
2. **Code comments** are the quick reference: what an item does, why
   it does it, and its citation.
3. **The facts tables** under [reference/facts/](reference/facts/README.md)
   hold the reads from the firmware and the hardware documents behind
   an item, one fact to a row with its citations. The `Facts:` line of
   the item's comment names their tags or fact ids.
4. **The architecture documents** hold the rest: the invariants that
   span crates, the reason for a design, and the facts too long for
   a comment.
