# `cellgov dev`

[Command reference](README.md) | [Exit codes](exit_codes.md) | [Global options](options.md) | [JSON output](json.md)

Maintainer tooling.

```
Usage: cellgov dev [OPTIONS] <COMMAND>
```

## `cellgov dev disasm`

Disassemble a guest ELF at a virtual address.

```console
$ cellgov dev disasm vfs/dev_hdd0/game/NPUA80001/USRDIR/EBOOT.BIN --vaddr 0x10381ce8
$ cellgov dev disasm dumps/flow.elf --vaddr 0x10000 --count 64 --symbolize
```

```
Usage: cellgov dev disasm [OPTIONS] --vaddr <HEX> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Guest ELF, PRX, or SELF. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--vaddr` | `HEX` | Virtual address to start at; must be 4-byte aligned. Required. |
| `--count` | `N` | Instruction count. Default `16`. |
| `--symbolize` | -- | Build the OPD function map and annotate branch targets. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.

Exit codes particular to this command:
  20   at least one word decoded to no instruction
  141  stdout was closed by a downstream reader
```

## `cellgov dev spu-disasm`

Disassemble an SPU image: an SPU ELF, one embedded in another file, or a raw local-store image.

```console
$ cellgov dev spu-disasm dumps/EBOOT.BIN
$ cellgov dev spu-disasm dumps/EBOOT.BIN --image 3 --count 64
$ cellgov dev spu-disasm dumps/job.bin --raw --skip 30 --base 4000
```

```
Usage: cellgov dev spu-disasm [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | SPU ELF, a file holding SPU ELFs, a SELF, or a raw image. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--image` | `N` | Disassemble the Nth SPU ELF found in the file, from 0. |
| `--raw` | -- | Read the file as a raw local-store image. |
| `--base` | `HEX` | Local-store address a raw image loads at. Default `0`. |
| `--skip` | `HEX` | Bytes at the start of a raw file that are not the image. Default `0`. |
| `--lsa` | `HEX` | Local-store address to start at; defaults to the ELF entry, or --base for a raw image. |
| `--count` | `N` | Instruction count. Default `16`. |

```
Input:
  An SPU ELF is disassembled from its entry point, or from --lsa. A file
  that holds SPU ELFs inside it (a PPU executable or PRX) lists them;
  --image N picks one. A local-store capture that boot run
  --save-spu-local-store wrote is disassembled from the unit's PC, or from
  --lsa. --raw reads the file, past --skip bytes, as a local-store image
  placed at --base.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.

Exit codes particular to this command:
  20   at least one word is no instruction the CBE runs
  141  stdout was closed by a downstream reader
```

## `cellgov dev spu-census`

Count the SPU instruction words of installed titles by mnemonic and decoder class.

```console
$ cellgov dev spu-census --all
$ cellgov dev spu-census --title flow --format json
```

```
Usage: cellgov dev spu-census [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Every title in the registry. |
| `--title` | `NAME` | One title, by short name. |

```
Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as skipped. Each SPU ELF found in them is
  counted once, however many files hold it: the words of its executable
  PT_LOAD segments. A title that ships inside the firmware is skipped.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

## `cellgov dev ppu-census`

Count the PPU instruction words of installed titles by architectural unit and by what CellGov does with each.

```console
$ cellgov dev ppu-census --all
$ cellgov dev ppu-census --title flow --format json
```

```
Usage: cellgov dev ppu-census [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Every title in the registry. |
| `--title` | `NAME` | One title, by short name. |

```
Scope:
  Every installed version of each title: the base tree and each update
  tree. Each ELF, SELF or SPRX file in them is read; a SELF this build
  cannot decrypt is listed as unread. Each PPU ELF found is counted once,
  however many files hold it: the words of its executable sections, or of
  its executable PT_LOAD segments when it has no section table. A title
  that ships inside the firmware is skipped.

Counts:
  Each word is counted under its architectural unit, as the PPU reference
  set names units: implemented (it decodes and CellGov runs it), refused
  (it decodes and every execution faults, by fault class), or not
  recognized (the decoder rejects it). --format json prints the census
  record that dev ppu-coverage-gen reads from docs/reference/ppu/census.json.

SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

## `cellgov dev ppu-coverage-gen`

Regenerate `docs/reference/ppu/coverage.md` from the tracked PPU evidence.

```console
$ cellgov dev ppu-coverage-gen
```

```
Usage: cellgov dev ppu-coverage-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--census` | `PATH` | The census record to read. Default `docs/reference/ppu/census.json`. |
| `--output` | `PATH` | The coverage table to write. Default `docs/reference/ppu/coverage.md`. |

## `cellgov dev prx-imports`

Print a PRX or executable's import table.

```console
$ cellgov dev prx-imports vfs/dev_flash/sys/external/libsysmodule.sprx
$ cellgov dev prx-imports dumps/EBOOT.BIN --module cellGcmSys
```

```
Usage: cellgov dev prx-imports [OPTIONS] <PATH>
```

| Argument | Description |
| --- | --- |
| `PATH` | A `.prx`, `.sprx`, or title executable. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--at` | `HEX` | Show only the import whose stub sits at this file-relative address. |
| `--module` | `NAME` | Show only imports from this module. |
| `--save-elf` | `PATH` | Write the decrypted plaintext ELF here. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

## `cellgov dev funcs`

Print the OPD-derived function map for an ELF or PRX.

```console
$ cellgov dev funcs vfs/dev_flash/sys/external/liblv2.sprx
$ cellgov dev funcs dumps/EBOOT.BIN --json
```

```
Usage: cellgov dev funcs [OPTIONS] <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Guest ELF, PRX, or SELF. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--json` | -- | Emit the map as JSON instead of a table. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

## `cellgov dev lv2-discover`

Locate the syscall dispatch table in a decrypted LV2 kernel.

```console
$ cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf
$ cellgov dev lv2-discover ../cellgov-output/lv2_kernel-3.55.elf --format json
```

```
Usage: cellgov dev lv2-discover [OPTIONS] <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted LV2 kernel ELF, or an SCE wrapper in a decrypt build. Required. |

```
SCE-wrapped input:
  this build has no decrypt support: plaintext ELF / PRX only. An
  SCE-wrapped input is refused by name, and --vfs-root names no path
  this build reads; rebuild with --features decrypt to read one.
```

## `cellgov dev lv2-census`

Emit the LV2 census rows for one firmware version.

```console
$ cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev lv2-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --replace-version
```

```
Usage: cellgov dev lv2-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--output-dir` | `DIR` | Write the archive rows to this directory. Default `docs/reference/lv2`. |
| `--replace-version` | -- | Replace all rows for this firmware with rows from the selected PUP. |

## `cellgov dev hypercall-census`

Emit the LV1 hypercall site rows of one LV2 kernel.

```console
$ cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev hypercall-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../hypercall-census
```

```
Usage: cellgov dev hypercall-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--output-dir` | `DIR` | Write the two hypercall site tables to this directory. Default `docs/reference/lv1`. |

## `cellgov dev repository-census`

Boot one LV2 kernel from its entry and emit its repository reads.

```console
$ cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192
$ cellgov dev repository-census ../cellgov-output/lv2_kernel-3.55.elf --fw 3.55 --pup-sha256 334e60a4ef5843a688c1c6aebf0951c3259429233c7a5aca5a24f0edad78a192 --output-dir ../repository-census --max-steps 200000
$ cellgov dev repository-census vfs/firmware/4.93/core_os/lv2_kernel.self --fw 4.93 --pup-sha256 158471fd834f8ea8036136b6aab43cd86c7ba73d79ca30e0af3c0fe0001cf365 --output-dir ../repository-census --dev-flash vfs/firmware/4.93/dev_flash --empty-dev-flash2 --dev-flash3 --dev-hdd0 vfs/dev_hdd0
```

```
Usage: cellgov dev repository-census [OPTIONS] --fw <VERSION> --pup-sha256 <SHA256> <ELF>
```

| Argument | Description |
| --- | --- |
| `ELF` | Decrypted kernel ELF, or a SELF the configured vault can open. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--fw` | `VERSION` | Select the firmware version from `pup.tsv`. Required. |
| `--pup-sha256` | `SHA256` | Use the source PUP's SHA-256 from `pup.tsv`. Required. |
| `--dev-flash` | `DIR` | Serve the files of this installed `dev_flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash`. |
| `--empty-dev-flash2` | -- | Serve an empty volume to the kernel for `/dev_flash2`. The layout is CellGov's own. Without it, the boot stops at the first read of `/dev_flash2`. |
| `--dev-flash3` | -- | Serve the files of the `dev_flash3` tree beside the `--dev-flash` tree to the kernel. Without it, the boot stops at the first read of `/dev_flash3`. |
| `--dev-hdd0` | `DIR` | Serve the files of this tree to the kernel as the volume of `/dev_hdd0`, and an empty volume for `/dev_hdd1`. Both layouts are CellGov's own. Without it, the boot stops at the first read of the disk's volumes. |
| `--list-storage-requests` | -- | List each storage read and write that the kernel asked for: the device, the region, the first sector and the number of sectors. |
| `--output-dir` | `DIR` | Write the repository read table to this directory. Default `docs/reference/lv1`. |
| `--max-steps` | `N` | Stop the boot after this many runtime steps. Default `10000000`. |
| `--no-guest-output` | -- | Do not show the text that the guest prints. Without this flag or --quiet, each line of it goes to stderr after the prefix `guest: `. |
| `--guest-output` | `FILE` | Write the bytes that the guest prints to this file, unchanged, also when the text is not shown. |
| `--no-log` | -- | Write no log of this boot. |
| `--log-dir` | `DIR` | Keep the logs of the last boots in this directory, instead of `log/` in the directory that encloses the PS3 VFS root. |
| `--log-level` | `LEVEL` | Write CellGov's messages down to this level to the log. The option never filters `kernel.tty`, `game.tty` or the guest's lines in `timeline.log`. The recent calls are written at every level. One of `fatal`, `error`, `warn`, `info`, `debug`, `trace`. Default `info`. |

## `cellgov dev rpcs3-attribute`

Answer which HLE call wrote a guest address, from a trace.

```console
$ cellgov dev rpcs3-attribute --trace hle.trace --addr 0x10000000 --len 0x40
$ cellgov dev rpcs3-attribute --trace hle.trace --ranked
```

```
Usage: cellgov dev rpcs3-attribute [OPTIONS] --trace <PATH> <--addr <HEX>|--list|--ranked|--name <SUBSTR>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--trace` | `PATH` | The HLE trace to read. Required. |
| `--addr` | `HEX` | Report the calls that wrote this guest address. |
| `--len` | `HEX` | Bytes covered from `--addr`, hex like the address (default 1). |
| `--list` | -- | List every call in the trace. |
| `--ranked` | -- | Rank the calls by how much they wrote. |
| `--name` | `SUBSTR` | Report only calls whose name contains this substring. |

## `cellgov dev fixture-gen`

Regenerate a title's cross-runner fixture directory.

```console
$ cellgov dev fixture-gen --manifest title_manifests/NPUA80001.toml --cellgov cellgov.json --rpcs3 rpcs3.json --fw 4.93 --game-ver base
```

```
Usage: cellgov dev fixture-gen [OPTIONS] --manifest <PATH> --cellgov <PATH> --rpcs3 <PATH>
```

| Option | Value | Description |
| --- | --- | --- |
| `--manifest` | `PATH` | The title manifest the fixture is generated for. Required. |
| `--cellgov` | `PATH` | CellGov's observation JSON. Required. |
| `--rpcs3` | `PATH` | The other runner's observation JSON. Required. |
| `--fixtures-dir` | `DIR` | Fixture tree the cell's directory is created under. |
| `--allow-divergence` | -- | Write the fixture even when the two observations disagree. |
| `--fw` | `VERSION` | Installed firmware version. Without it, a disc title boots the firmware its record says it shipped with. Any other title, or a disc whose record names none, boots the only installed firmware. With none or several installed, the store refuses. |
| `--game-ver` | `base\|VERSION` | Installed content version; may be omitted when exactly one is a candidate. |
| `--firmware-dir` | `DIR` | A `sys/external` tree outside the store. Marks the run unmanaged, so it carries no firmware version. |

## `cellgov dev titles-gen`

Regenerate the title documents from the registry and fixtures.

```console
$ cellgov dev titles-gen
```

```
Usage: cellgov dev titles-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--registry` | `DIR` | Title registry directory. |
| `--fixtures-dir` | `DIR` | Cross-runner fixture directory. |
| `--output-dir` | `DIR` | Directory the generated documents are written under. |

## `cellgov dev cli-gen`

Regenerate the `docs/cli/` pages from this command tree.

```console
$ cellgov dev cli-gen
```

```
Usage: cellgov dev cli-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `DIR` | Directory to write the reference pages into. |

## `cellgov dev workspace-gen`

Regenerate Cargo-derived regions of `docs/architecture/workspace.md`.

```console
$ cellgov dev workspace-gen
```

```
Usage: cellgov dev workspace-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output` | `PATH` | Architecture document to update. |

## `cellgov dev relations-gen`

Regenerate the SPU sequence-relation catalog from its rows.

```console
$ cellgov dev relations-gen
```

```
Usage: cellgov dev relations-gen [OPTIONS]
```

| Option | Value | Description |
| --- | --- | --- |
| `--output-dir` | `DIR` | Directory that receives the catalog's Markdown and JSON files. |

## `cellgov dev relations-check`

Check a fused form's result states against the relation catalog.

```console
$ cellgov dev relations-check fused_results.json
```

```
Usage: cellgov dev relations-check [OPTIONS] <FILE>
```

| Argument | Description |
| --- | --- |
| `FILE` | The result-state file. Required. |

```
Input:
  FILE holds result states. Each entry names a catalog row, a register
  assignment, a start state, and the state a fused form leaves from it;
  docs/reference/spu/sequence_relations.md gives the form. The command
  runs the row's sequence A from each start state and compares the
  complete observed state. It runs nothing from the file. A result state
  that differs gives status 4.
```

## `cellgov dev completions`

Print a shell completion script for this command tree.

```console
$ cellgov dev completions bash
$ cellgov dev completions pwsh
```

```
Usage: cellgov dev completions [OPTIONS] <SHELL>
```

| Argument | Description |
| --- | --- |
| `SHELL` | Shell the script is written for. One of `bash`, `zsh`, `pwsh`. Required. |

```
The script goes to stdout; redirect it to where the shell reads it:

  bash  cellgov dev completions bash > ~/.local/share/bash-completion/completions/cellgov
  zsh   cellgov dev completions zsh > "${fpath[1]}/_cellgov"
  pwsh  cellgov dev completions pwsh >> $PROFILE

Exit codes particular to this command:
  141  stdout was closed by a downstream reader
```

## `cellgov dev gen-manifest`

Emit a title-manifest stub from an install record.

```console
$ cellgov dev gen-manifest --title-id NPUA80001
$ cellgov dev gen-manifest --firmware 4.93
$ cellgov dev gen-manifest --record vfs/.cellgov/installs/titles/NPUA80001/base.install.toml --force
```

```
Usage: cellgov dev gen-manifest [OPTIONS] <--record <PATH>|--title-id <ID>|--firmware <VERSION>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--record` | `PATH` | An install record to read directly. |
| `--title-id` | `ID` | A title id whose base record is looked up under `--installs`. |
| `--firmware` | `VERSION` | A firmware version whose record is looked up under `--installs`. |
| `--installs` | `DIR` | Install-records directory `--title-id` and `--firmware` are resolved under. |
| `--registry` | `DIR` | Registry directory the stub is written into. |
| `--force` | -- | Overwrite an existing manifest. |

```
Notes:
  A title's base record generates that title's manifest; a title-update
  record is refused by name. The stub's system_ver is read from the
  installed tree's PARAM.SFO. That tree, and the record directory
  --title-id and --firmware default to, sit under the store root
  --vfs-root names, so the tree must be present there. A firmware
  record generates the manifest for the system software the firmware
  ships. That manifest names no firmware version: the store holds the
  version, and the manifest resolves against whichever firmware --fw
  selects.
```

## `cellgov dev record-anchors`

Re-measure titles and rewrite their committed anchors.

```console
$ cellgov dev record-anchors --title flow
$ cellgov dev record-anchors --all --fw 4.93
```

```
Usage: cellgov dev record-anchors [OPTIONS] <--all|--title <NAME>>
```

| Option | Value | Description |
| --- | --- | --- |
| `--all` | -- | Re-measure every title in the registry. |
| `--title` | `NAME` | Re-measure one title by short name. |
| `--fw` | `VERSION` | Record only the declared cells at this firmware version. |
| `--game-ver` | `base\|VERSION` | Record only the declared cells at this game version. |
| `--registry` | `DIR` | Registry directory; must be the one the measurement reads. |

## `cellgov dev oracle-gap`

Build the local oracle-gap overlay from the operator checkout.

```console
$ cellgov dev oracle-gap
```

```
Usage: cellgov dev oracle-gap [OPTIONS]
```

## `cellgov dev ppu-trace-replay`

Replay an RPCS3 PPU instruction trace and report each decoded kind.

```console
$ cellgov dev ppu-trace-replay target/ppu_trace.bin --references crates/cellgov_fuzz/tests/fixtures/ppu_reference
$ cellgov dev ppu-trace-replay target/ppu_trace.bin --skip-context-dependent --format json
```

```
Usage: cellgov dev ppu-trace-replay [OPTIONS] <TRACE>
```

| Argument | Description |
| --- | --- |
| `TRACE` | The trace the patched RPCS3 wrote. Required. |

| Option | Value | Description |
| --- | --- | --- |
| `--references` | `DIR` | Directory of PPU reference files whose console vectors decide a failure. |
| `--skip-context-dependent` | -- | Count the reservation and time-base records as skipped. |
| `--max-failures` | `N` | Most failures to list; the counts cover every record. Default `20`. |

```
Failure classes:
  undefined          the documents leave every differing bit undefined
  cellgov-defect     a console vector with the record's inputs agrees with RPCS3
  rpcs3-divergence   a console vector with the record's inputs agrees with CellGov
  context-dependent  the outcome depends on state one replayed instruction lacks
  unclassified       no other class fits

Exit codes particular to this command:
  1   a failure is a cellgov-defect or unclassified; also the shared
      failed-operation status when TRACE or --references could not be
      read or parsed
  10  no failure needs triage and no record was replayed: the trace
      holds none, or --skip-context-dependent skipped every one
  141 stdout was closed by a downstream reader
```

## Subcommand pages

- [`cellgov dev ref`](dev_ref.md): Query the archives under docs/reference from the workspace root.
- [`cellgov dev fuzz`](dev_fuzz.md): Run a typed interpreter or decoder campaign.

Generated by `cellgov dev cli-gen`. Do not hand-edit; rerun the
generator after changing a command, a flag, or an example.
