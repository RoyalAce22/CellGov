# `cellgov dev ref facts`

[Command reference](README.md) | [Exit codes](exit_codes.md) | [Global options](options.md)

Look up, add and change facts and their sources.

```
Usage: cellgov dev ref facts [OPTIONS] <COMMAND>
```

## `cellgov dev ref facts list`

List facts that match all supplied filters.

```console
$ cellgov dev ref facts list --tag unit:ppu --image lv1 --fw 4.93
```

```
Usage: cellgov dev ref facts list [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--tag` | `TAG` | Select facts with this tag. |
| `--image` | `IMAGE` | Select facts about this image. |
| `--fw` | `FW` | Select one firmware version. |
| `--all` | -- | Include withdrawn facts. |

```
Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts show`

Show a fact with its citations, tags and replacement.

```console
$ cellgov dev ref facts show hw.ppu.kernel_partition.1 --all
```

```
Usage: cellgov dev ref facts show [OPTIONS] <ID>
```

| Argument | Description |
| --- | --- |
| `ID` | The fact id. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Include withdrawn facts. |

```
Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts find`

Find facts at an address or overlapping an inclusive address range.

```console
$ cellgov dev ref facts find 0x2c47a4
$ cellgov dev ref facts find 0x2c47ac-0x2c47bc
```

```
Usage: cellgov dev ref facts find [OPTIONS] <ADDRESS>
```

| Argument | Description |
| --- | --- |
| `ADDRESS` | A hex address or a range such as 0x100-0x180. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Include withdrawn facts. |

```
Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts add`

Add one fact with its citations and tags to the text tables.

```console
$ cellgov dev ref facts add lv1.area.call.check_order --text-file text.txt --evidence disasm --fw 4.93 --image lv1 --address 0x2ea35c --cite-file sources.txt --tag image:lv1
$ cellgov dev ref facts add hw.area.unread_value --text-file text.txt --evidence capture --stated
```

```
Usage: cellgov dev ref facts add [OPTIONS] --evidence <EVIDENCE> <ID>
```

| Argument | Description |
| --- | --- |
| `ID` | The new fact's id: lowercase words of letters, digits and `_`, joined by `.`. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--text` | `TEXT` | The fact, one sentence in the present tense. |
| `--text-file` | `FILE` | Read the fact from a file of one line, or from standard input (-). |
| `--evidence` | `EVIDENCE` | The kind of source that the fact rests on. One of `disasm`, `capture`, `census`, `outside`, `image_search`, `document`. Required. |
| `--cite` | `CITATION` | One source of the fact, written whole. Repeat the option for each source. |
| `--cite-file` | `FILE` | Read sources from a file, one on each line, or from standard input (-). |
| `--stated` | -- | Record a fact that has no source yet. Its status is `stated`. |
| `--tag` | `TAG` | A tag of `tag.tsv`. Repeat the option for each tag. |
| `--fw` | `FW` | The firmware version that the fact was read on. |
| `--image` | `IMAGE` | The firmware image that the fact was read from, such as `lv1`. |
| `--address` | `ADDRESS` | The address or range in the image, in lowercase hex. It needs --fw and --image. |

```
Shell quoting:
  Fact text and citations hold backticks, quotes and spaces. A file or
  standard input (-) carries them unchanged in every shell. One option of a
  command can read standard input. A single-quoted argument also works, if
  the text has no single or double quote.

Git Bash:
cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file - <<'EOF'
The handler's `r3` check runs first.
EOF

PowerShell:
@'
The handler's `r3` check runs first.
'@ | cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file -

Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts edit`

Change the text, the columns, the citations or the tags of a fact.

```console
$ cellgov dev ref facts edit lv1.area.call.check_order --text-file text.txt
$ cellgov dev ref facts edit lv1.area.call.check_order --cite-file sources.txt --remove-tag unit:ppu
```

```
Usage: cellgov dev ref facts edit [OPTIONS] <--text <TEXT>|--text-file <FILE>|--evidence <EVIDENCE>|--cite <CITATION>|--cite-file <FILE>|--remove-cite <CITATION>|--tag <TAG>|--remove-tag <TAG>|--fw <FW>|--image <IMAGE>|--address <ADDRESS>|--replaced-by <ID>> <ID>
```

| Argument | Description |
| --- | --- |
| `ID` | The id of the fact. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--text` | `TEXT` | The new text, one sentence in the present tense. |
| `--text-file` | `FILE` | Read the new text from a file of one line, or from standard input (-). |
| `--evidence` | `EVIDENCE` | The kind of source that the fact rests on. One of `disasm`, `capture`, `census`, `outside`, `image_search`, `document`. |
| `--cite` | `CITATION` | Add a source. A stated fact becomes current. Repeat the option for each source. |
| `--cite-file` | `FILE` | Add sources from a file, one on each line, or from standard input (-). |
| `--remove-cite` | `CITATION` | Remove a source, written whole. Repeat the option for each source. |
| `--tag` | `TAG` | Add a tag of `tag.tsv`. Repeat the option for each tag. |
| `--remove-tag` | `TAG` | Remove a tag from the fact. Repeat the option for each tag. |
| `--fw` | `FW` | The firmware version, or `none`. |
| `--image` | `IMAGE` | The firmware image, or `none`. |
| `--address` | `ADDRESS` | The address or range in lowercase hex, or `none`. |
| `--replaced-by` | `ID` | Another live replacement for a fact that is already withdrawn. |

```
Shell quoting:
  Fact text and citations hold backticks, quotes and spaces. A file or
  standard input (-) carries them unchanged in every shell. One option of a
  command can read standard input. A single-quoted argument also works, if
  the text has no single or double quote.

Git Bash:
cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file - <<'EOF'
The handler's `r3` check runs first.
EOF

PowerShell:
@'
The handler's `r3` check runs first.
'@ | cellgov dev ref facts add ID --evidence disasm --cite 'CITATION' --text-file -

Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts withdraw`

Mark a wrong fact as withdrawn and name the live fact that replaces it.

```console
$ cellgov dev ref facts withdraw lv1.area.call.check_order --replaced-by lv1.area.call.check_order_2
```

```
Usage: cellgov dev ref facts withdraw [OPTIONS] --replaced-by <ID> <ID>
```

| Argument | Description |
| --- | --- |
| `ID` | The id of the wrong fact. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--replaced-by` | `ID` | The id of the live fact that replaces it. Required. |

```
The row and its citations stay. Earlier withdrawn rows that name the fact as
their replacement then name the live one. A `Facts:` line in code that names
the withdrawn id fails the facts line guard. Name the replacement there.

Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev ref facts check`

Check every row rule of the text tables.

```console
$ cellgov dev ref facts check
```

```
Usage: cellgov dev ref facts check [OPTIONS]
```

```
Run the command from the workspace root. It checks every row rule before it
writes, and a refused change writes no file. It does not resolve a citation
tag: the citation guard (cellgov_testkit, citation_guard) does. See
docs/reference/facts/README.md for the rules of a row.

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## Subcommand pages

- [`cellgov dev ref facts tag`](dev_ref_facts_tag.md): Add a tag that facts can then use.

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
